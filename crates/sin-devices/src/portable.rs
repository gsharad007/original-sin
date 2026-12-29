//! Phones and cameras that Windows shows only under This PC.
//!
//! Windows reaches them over MTP or PTP without a drive letter. Rust cannot
//! reach them without unsafe code, so a PowerShell script asks the Windows
//! shell for them.
//!
//! Their new photos are copied into a staging folder, which is then
//! imported like any other folder. After a clean import, the copies are
//! dropped and remembered, so the next import copies only what is new.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use sin_engine::Cancel;

use super::process::Process;

/// Where a device's photos are, as the Windows shell names the way there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Portable {
    /// The folder the way starts from: This PC, or a folder in tests.
    root: Option<PathBuf>,
    /// The names from there to the DCIM folder, the device's first.
    route: Vec<String>,
}

impl Portable {
    /// The way to a device's DCIM folder from `root`, or This PC when none.
    #[must_use]
    pub const fn new(root: Option<PathBuf>, route: Vec<String>) -> Self {
        Self { root, route }
    }

    /// The way to the photos, for showing: `Pixel 8 > Internal shared
    /// storage > DCIM`, each `>` a single angle quote.
    #[must_use]
    pub fn shown(&self) -> String {
        self.route.join(" \u{203a} ")
    }

    /// The names that tell the storage the photos are on: the device's, and
    /// its card's if it says.
    #[must_use]
    pub fn storage(&self) -> &[String] {
        self.route.split_last().map_or(&[], |(_dcim, storage)| storage)
    }

    /// The first lines every script reads: where to start, and the way.
    fn header(&self) -> String {
        let root = self.root.as_ref().map(|r| r.display().to_string()).unwrap_or_default();
        format!("{root}\n{}\n", self.route.join("\t"))
    }
}

/// What a script is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    /// Lists the DCIM folders of the devices.
    Find,
    /// Lists the files under a DCIM folder, with their sizes.
    List,
    /// Copies the files it is given into a folder.
    Copy,
}

impl Script {
    /// The PowerShell that does it.
    #[must_use]
    pub fn text(self) -> String {
        let task = match self {
            Self::Find => FIND,
            Self::List => LIST,
            Self::Copy => COPY,
        };
        format!("{COMMON}\n{task}")
    }
}

/// Runs the scripts: PowerShell on Windows, something pretending in tests.
pub trait Shell {
    /// Runs `script` with `input`, handing `heard` each line it writes
    /// until `heard` says to stop.
    ///
    /// # Errors
    ///
    /// Fails when the script cannot be started or ends with an error.
    fn run(
        &self,
        script: Script,
        input: &str,
        heard: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String>;
}

/// The real Windows shell, through PowerShell.
pub struct PowerShell;

impl Shell for PowerShell {
    fn run(
        &self,
        script: Script,
        input: &str,
        heard: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        Process::powershell(&script.text()).run(input, heard)
    }
}

/// The devices with a DCIM folder under `root` (This PC when `None`), each
/// named for showing. A device with photos on two cards shows twice, the
/// card named too.
pub fn find(shell: &dyn Shell, root: Option<&Path>) -> Vec<(String, Portable)> {
    let start = Portable::new(root.map(Path::to_path_buf), Vec::new());
    let mut routes = Vec::new();
    let heard = shell.run(Script::Find, &start.header(), &mut |line| {
        let route: Vec<String> = line.split('\t').map(str::to_owned).collect();
        if route.len() > 1 {
            routes.push(route);
        }
        true
    });
    if heard.is_err() {
        return Vec::new();
    }
    named(routes, root)
}

fn named(routes: Vec<Vec<String>>, root: Option<&Path>) -> Vec<(String, Portable)> {
    let mut per_device: BTreeMap<String, usize> = BTreeMap::new();
    for device in routes.iter().filter_map(|route| route.first()) {
        *per_device.entry(device.clone()).or_default() += 1;
    }
    let name = |route: &[String]| match route {
        [device, card, _, ..] if per_device.get(device).is_some_and(|&n| n > 1) => {
            format!("{device} \u{2013} {card}")
        }
        _ => route.first().cloned().unwrap_or_default(),
    };
    let root = root.map(Path::to_path_buf);
    routes.into_iter().map(|route| (name(&route), Portable::new(root.clone(), route))).collect()
}

/// What copying from a device did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Staged {
    /// Where the copies are, to import from.
    pub folder: PathBuf,
    /// Files copied this time.
    pub copied: usize,
    /// Files copied before and still waiting to be imported.
    pub kept: usize,
    /// Files imported before, remembered and not copied again.
    pub remembered: usize,
    /// Each failure, as `name: why`.
    pub failed: Vec<String>,
    /// Whether it was stopped before the end.
    pub stopped: bool,
}

impl Staged {
    /// How many files wait in the staging folder to be imported.
    #[must_use]
    pub const fn waiting(&self) -> usize {
        self.copied + self.kept
    }
}

/// A file on the device: its size and where it is under DCIM.
type Listed = (u64, String);

/// Copies the photos on the device that are new into `into`, telling how
/// many of how many are done as it goes.
///
/// # Errors
///
/// Fails when the device cannot be read or a copy cannot be written.
pub fn stage(
    shell: &dyn Shell,
    portable: &Portable,
    into: &Path,
    cancel: &Cancel,
    told: &dyn Fn(usize, usize),
) -> Result<Staged, String> {
    let listed = list(shell, portable)?;
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let mut staged = Staged { folder: into.to_path_buf(), ..Staged::default() };
    let wanted = wanted(listed, into, &mut staged);
    told(0, wanted.len());
    if !wanted.is_empty() {
        copy(shell, portable, &wanted, &mut staged, (cancel, told))?;
    }
    staged.stopped = cancel.is_requested();
    Ok(staged)
}

/// Every file under the device's DCIM folder.
fn list(shell: &dyn Shell, portable: &Portable) -> Result<Vec<Listed>, String> {
    let mut listed = Vec::new();
    shell.run(Script::List, &portable.header(), &mut |line| {
        let parsed = line
            .split_once('\t')
            .and_then(|(size, relative)| Some((size.trim().parse().ok()?, relative.to_owned())));
        listed.extend(parsed);
        true
    })?;
    Ok(listed)
}

/// The listed files still to copy: not already staged whole, nor imported
/// before. Counts the rest. A file of the right size alone may be half
/// written, with its room taken first.
fn wanted(listed: Vec<Listed>, into: &Path, staged: &mut Staged) -> Vec<Listed> {
    let (imported, arrived) = (noted(&memory(into)), noted(&arrivals(into)));
    let mut wanted = Vec::new();
    for (size, relative) in listed {
        let Some(path) = safe(&relative).map(|r| into.join(r)) else { continue };
        let here = fs::metadata(&path).map(|m| m.len()).ok();
        let listed = (size, relative);
        if here == Some(size) && arrived.contains(&listed) {
            staged.kept += 1;
        } else if imported.contains(&listed) {
            staged.remembered += 1;
        } else {
            drop(here.map(|_| fs::remove_file(&path)));
            wanted.push(listed);
        }
    }
    wanted
}

fn copy(
    shell: &dyn Shell,
    portable: &Portable,
    wanted: &[Listed],
    staged: &mut Staged,
    (cancel, told): (&Cancel, &dyn Fn(usize, usize)),
) -> Result<(), String> {
    let sizes: BTreeMap<&str, u64> = wanted.iter().map(|(s, r)| (r.as_str(), *s)).collect();
    let input = format!("{}{}\n{}", portable.header(), staged.folder.display(), lines(wanted));
    let mut done = HashSet::new();
    let ran = shell.run(Script::Copy, &input, &mut |line| {
        if let Some(relative) = heard_copy(line, &sizes, staged) {
            done.insert(relative);
        }
        told(done.len(), wanted.len());
        !cancel.is_requested()
    });
    match ran {
        Err(why) if done.is_empty() => Err(why),
        ran => {
            let why = ran.err().unwrap_or_else(|| "It was not copied.".to_owned());
            let missing = sizes.keys().filter(|r| !done.contains(**r));
            let unfinished = missing.map(|r| format!("{r}: {why}"));
            staged.failed.extend(unfinished.take_while(|_| !cancel.is_requested()));
            Ok(())
        }
    }
}

/// Takes in one line from the copying script: `ok`, or `no` with why.
/// Returns the file it was about.
fn heard_copy(line: &str, sizes: &BTreeMap<&str, u64>, staged: &mut Staged) -> Option<String> {
    let mut parts = line.splitn(3, '\t');
    let (verdict, relative) = (parts.next()?, parts.next()?);
    let size = *sizes.get(relative)?;
    let path = safe(relative).map(|r| staged.folder.join(r));
    let arrived = path.and_then(|p| fs::metadata(p).ok()).is_some_and(|m| m.len() == size);
    match (verdict, arrived) {
        ("ok", true) => {
            staged.copied += 1;
            // WHY: a file not noted is only copied again
            drop(note(&arrivals(&staged.folder), &[(size, relative.to_owned())]));
        }
        ("ok", false) => staged.failed.push(format!("{relative}: It did not arrive whole.")),
        _ => staged.failed.push(format!("{relative}: {}", parts.next().unwrap_or("Not copied."))),
    }
    Some(relative.to_owned())
}

/// A path from the device as a safe relative path: no way out of the
/// staging folder, and no names Windows refuses.
fn safe(relative: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in relative.split('/') {
        let tidy: String = part
            .chars()
            .map(|c| if c.is_control() || r#"\:*?"<>|"#.contains(c) { '_' } else { c })
            .collect();
        let tidy = tidy.trim_end_matches(['.', ' ']);
        if tidy.is_empty()
            || !matches!(Path::new(tidy).components().next(), Some(Component::Normal(_)))
        {
            return None;
        }
        path.push(tidy);
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

/// Drops the copies in `into` after they were imported, remembering each
/// so that it is not copied again. Returns how many were dropped.
///
/// # Errors
///
/// Fails when the list of copies already imported cannot be written.
pub fn forget(into: &Path) -> io::Result<usize> {
    let files: Vec<(u64, String, PathBuf)> = walkdir::WalkDir::new(into)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let relative = e.path().strip_prefix(into).ok()?.to_string_lossy().replace('\\', "/");
            Some((e.metadata().ok()?.len(), relative, e.path().to_path_buf()))
        })
        .collect();
    let listed: Vec<Listed> =
        files.iter().map(|(size, relative, _)| (*size, relative.clone())).collect();
    note(&memory(into), &listed)?;
    for (_, _, path) in &files {
        fs::remove_file(path)?;
    }
    drop(fs::remove_file(arrivals(into)));
    Ok(files.len())
}

/// Files as the scripts and the memory write them: `size<tab>path` lines.
fn lines(files: &[Listed]) -> String {
    files
        .iter()
        .fold(String::new(), |text, (size, relative)| text + &format!("{size}\t{relative}\n"))
}

/// Adds these files to a list of them.
fn note(list: &Path, files: &[Listed]) -> io::Result<()> {
    let mut list = fs::OpenOptions::new().create(true).append(true).open(list)?;
    io::Write::write_all(&mut list, lines(files).as_bytes())
}

/// The files on such a list.
fn noted(list: &Path) -> HashSet<Listed> {
    let text = fs::read_to_string(list).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let (size, relative) = line.split_once('\t')?;
            Some((size.parse().ok()?, relative.to_owned()))
        })
        .collect()
}

/// Where the files imported from a device are remembered: beside its
/// staging folder, so that importing that folder never sees it.
fn memory(into: &Path) -> PathBuf {
    beside(into, ".imported")
}

/// Where the files that all arrived in a staging folder are noted.
fn arrivals(into: &Path) -> PathBuf {
    beside(into, ".arrived")
}

fn beside(into: &Path, ending: &str) -> PathBuf {
    let mut name = into.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    into.with_file_name(name)
}

/// Reads the first lines every script is given and opens the way to the
/// photos. Folders go by the names the shell shows; files by their real
/// names, since the shell may hide extensions.
const COMMON: &str = r#"
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding $false
[Console]::InputEncoding = $utf8
[Console]::OutputEncoding = $utf8
$in = [Console]::In
$root = $in.ReadLine()
$route = @($in.ReadLine() -split "`t" | Where-Object { $_ -ne '' })
$shell = New-Object -ComObject Shell.Application
if ($root -eq '') { $top = $shell.Namespace(17) } else { $top = $shell.Namespace($root) }
if ($null -eq $top) { throw "Windows could not open $root" }

function Is-Folder($item) {
    if (-not $item.IsFolder) { return $false }
    return (-not $item.IsFileSystem) -or [IO.Directory]::Exists($item.Path)
}

function Name-Of($item) {
    if (Is-Folder $item) { return [string]$item.Name }
    $name = $null
    try { $name = $item.ExtendedProperty('System.FileName') } catch {}
    if (-not $name) { $name = $item.Name }
    return [string]$name
}

function Open-Route($folder, $names) {
    foreach ($name in $names) {
        $next = $null
        foreach ($item in $folder.Items()) {
            if ((Is-Folder $item) -and (Name-Of $item) -eq $name) { $next = $item.GetFolder; break }
        }
        if ($null -eq $next) { throw "$name is not there any more. Is the device still plugged in and unlocked?" }
        $folder = $next
    }
    return $folder
}
"#;

/// Lists each device's DCIM folders, a card or storage deep at most. On
/// This PC, drives with letters are left to the drive search.
const FIND: &str = r#"
function Find-Dcim($folder, $route, $depth) {
    foreach ($item in $folder.Items()) {
        if (-not (Is-Folder $item)) { continue }
        $name = Name-Of $item
        $here = @($route) + $name
        if ($name -eq 'DCIM') { [Console]::Out.WriteLine(($here -join "`t")) }
        elseif ($depth -gt 1) { Find-Dcim $item.GetFolder $here ($depth - 1) }
    }
}
$base = Open-Route $top $route
foreach ($device in $base.Items()) {
    if (-not (Is-Folder $device)) { continue }
    if ($root -eq '' -and $device.IsFileSystem) { continue }
    Find-Dcim $device.GetFolder @(Name-Of $device) 2
}
"#;

/// Lists every file under the DCIM folder as `size<tab>path`.
const LIST: &str = r#"
function List($folder, $prefix) {
    foreach ($item in $folder.Items()) {
        $name = Name-Of $item
        if (Is-Folder $item) { List $item.GetFolder ($prefix + $name + '/') ; continue }
        $size = $null
        try { $size = $item.ExtendedProperty('System.Size') } catch {}
        if ($null -eq $size) { $size = $item.Size }
        [Console]::Out.WriteLine("$size`t$prefix$name")
    }
}
List (Open-Route $top $route) ''
"#;

/// Copies each `size<tab>path` it reads into the folder on the third line,
/// waiting for each copy to arrive whole, and answers `ok<tab>path` or
/// `no<tab>path<tab>why`.
const COPY: &str = r#"
$dest = $in.ReadLine()
$source = Open-Route $top $route
$folders = @{ '' = $source }
function Folder-For($dir) {
    if (-not $folders.ContainsKey($dir)) {
        $folders[$dir] = Open-Route $source @($dir -split '/' | Where-Object { $_ -ne '' })
    }
    return $folders[$dir]
}
function Wait-For($file, $size) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $limit = 60000 + $size / 1000
    while ($true) {
        if ([IO.File]::Exists($file) -and (New-Object IO.FileInfo $file).Length -eq $size) {
            try { [IO.File]::Open($file, 'Open', 'Read', 'None').Close(); return } catch {}
        }
        if ($clock.ElapsedMilliseconds -gt $limit) { throw 'Copying took too long.' }
        Start-Sleep -Milliseconds 100
    }
}
while ($null -ne ($line = $in.ReadLine())) {
    if ($line -eq '') { continue }
    $size, $relative = $line -split "`t", 2
    $cut = $relative.LastIndexOf('/')
    $dir = if ($cut -ge 0) { $relative.Substring(0, $cut) } else { '' }
    $name = $relative.Substring($cut + 1)
    try {
        $item = $null
        foreach ($candidate in (Folder-For $dir).Items()) {
            if (-not (Is-Folder $candidate) -and (Name-Of $candidate) -eq $name) { $item = $candidate; break }
        }
        if ($null -eq $item) { throw 'It is not on the device any more.' }
        $target = Join-Path $dest ($dir -replace '/', '\')
        [void][IO.Directory]::CreateDirectory($target)
        $shell.Namespace($target).CopyHere($item, 1556)
        Wait-For (Join-Path $target $name) ([long]$size)
        [Console]::Out.WriteLine("ok`t$relative")
    } catch {
        [Console]::Out.WriteLine("no`t$relative`t$($_.Exception.Message -replace '\s+', ' ')")
    }
}
"#;

#[cfg(test)]
mod tests;
