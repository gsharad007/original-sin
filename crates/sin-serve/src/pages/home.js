'use strict';

const $ = id => document.getElementById(id);

// What is asked for, as the address of the page keeps it.
const wanted = () => {
    const asked = new URLSearchParams($('among').value);
    if ($('words').value.trim()) asked.set('q', $('words').value.trim());
    return asked;
};

const ask = async address => {
    const reply = await fetch(address);
    if (reply.status === 401) location.reload();
    if (!reply.ok) throw new Error(await reply.text());
    return reply.json();
};

let photos = [];
let total = 0;
let round = 0;
let loading;
let found = '';
let month;

const monthOf = photo => photo.day
    ? new Date(photo.day + 'T12:00').toLocaleDateString(undefined, { month: 'long', year: 'numeric' })
    : photo.when || 'No date';

const counted = (count, one, many) => count.toLocaleString() + ' ' + (count === 1 ? one : many);

const picture = (size, photo) => '/' + size + '/' + photo.id + (photo.look && '?look=' + photo.look);

const tile = (photo, at) => {
    const button = document.createElement('button');
    button.className = photo.video ? 'photo video' : 'photo';
    button.dataset.at = at;
    const image = new Image();
    image.loading = 'lazy';
    image.decoding = 'async';
    image.alt = photo.about || 'Photo';
    image.src = picture('small', photo);
    button.append(image);
    return button;
};

const heading = text => {
    const line = document.createElement('h2');
    line.textContent = text;
    return line;
};

const add = some => {
    const parts = some.flatMap((photo, index) => {
        const button = tile(photo, photos.length + index);
        const named = monthOf(photo);
        if (named === month) return [button];
        month = named;
        return [heading(named), button];
    });
    photos.push(...some);
    $('photos').append(...parts);
};

// The next photos, or why there are none now; once for all who ask meanwhile.
const load = async () => {
    const now = round;
    const asked = wanted();
    asked.set('from', photos.length);
    let told;
    let failed = '';
    try {
        told = await ask('/api/photos?' + asked);
    } catch (error) {
        failed = (!(error instanceof TypeError) && error.message) || 'The computer does not answer.';
    }
    if (now !== round) return '';
    loading = undefined;
    $('again').hidden = !failed;
    $('again').textContent = failed + ' Try again';
    if (!failed) take(told);
    $('said').textContent = failed || found;
    return failed;
};

const take = told => {
    total = told.total;
    if (!photos.length) found = told.answer || counted(total, 'photo', 'photos');
    add(told.photos);
};

const more = () => {
    if (round && photos.length >= total) return '';
    loading ??= load();
    return loading;
};

// Asks for more until the end of the photos is out of sight.
const fill = async () => {
    const before = photos.length;
    await more();
    if (photos.length > before && $('end').getBoundingClientRect().top < innerHeight + 1500) fill();
};

const start = () => {
    round += 1;
    photos = [];
    total = Infinity;
    loading = undefined;
    month = undefined;
    $('again').hidden = true;
    $('photos').replaceChildren();
    history.replaceState(null, '', '#' + wanted());
    scrollTo(0, 0);
    return fill();
};

// Looking at one photo.

let current = 0;
// Where the steps taken lead while photos on the way there still load.
let ahead;

const screen = photo => {
    if (!photo.video) {
        const image = new Image();
        image.alt = photo.about || 'Photo';
        image.src = picture('large', photo);
        return image;
    }
    const video = document.createElement('video');
    video.controls = video.autoplay = video.playsInline = true;
    video.poster = picture('small', photo);
    video.src = '/file/' + photo.id;
    return video;
};

const look = at => {
    const photo = photos[at];
    if (!photo) return;
    current = at;
    ahead = undefined;
    $('stage').replaceChildren(screen(photo));
    $('about').textContent = photo.about;
    $('save').href = '/file/' + photo.id + '?save=1';
    $('before').disabled = at === 0;
    $('after').disabled = at + 1 >= total;
    if (at + 5 > photos.length) more();
    const next = photos[at + 1];
    if (next && !next.video) new Image().src = picture('large', next);
};

const open = at => {
    look(at);
    $('viewer').showModal();
    history.pushState('viewer', '');
};

// A photo that is not here yet is waited for, and asked for again if that
// failed before.
const step = async by => {
    const to = (ahead ?? current) + by;
    if (to < photos.length || to >= total) {
        look(to);
        return;
    }
    const waits = ahead !== undefined;
    ahead = to;
    if (waits) return;
    $('about').textContent = 'One moment.';
    const failed = await more();
    if (ahead === undefined || !$('viewer').open) return;
    if (!failed) look(Math.min(ahead, photos.length - 1));
    ahead = undefined;
    if (failed) $('about').textContent = failed;
};

$('photos').addEventListener('click', event => {
    const button = event.target.closest('.photo');
    if (button) open(Number(button.dataset.at));
});
$('before').addEventListener('click', () => step(-1));
$('after').addEventListener('click', () => step(1));
$('close').addEventListener('click', () => $('viewer').close());
$('viewer').addEventListener('close', () => {
    $('stage').replaceChildren();
    document.querySelector('[data-at="' + current + '"]')?.focus();
    if (history.state === 'viewer') history.back();
});
$('viewer').addEventListener('keydown', event => {
    if (event.target.localName === 'video') return;
    if (event.key === 'ArrowLeft') step(-1);
    if (event.key === 'ArrowRight') step(1);
});
addEventListener('popstate', () => $('viewer').close());

let touched;
$('stage').addEventListener('touchstart', event => {
    const single = event.touches.length === 1 && (visualViewport?.scale ?? 1) === 1;
    touched = single ? event.touches[0] : undefined;
}, { passive: true });
$('stage').addEventListener('touchend', event => {
    if (!touched) return;
    const [across, down] = [event.changedTouches[0].clientX - touched.clientX, event.changedTouches[0].clientY - touched.clientY];
    if (Math.abs(across) > 50 && Math.abs(across) > 2 * Math.abs(down)) step(across > 0 ? -1 : 1);
});

// Sending photos.

let sender;

const post = (file, heard) => new Promise((resolve, reject) => {
    sender = new XMLHttpRequest();
    const asked = new URLSearchParams({ name: file.name, changed: file.lastModified });
    sender.open('POST', '/api/send?' + asked);
    sender.upload.onprogress = event => heard(event.loaded);
    sender.onload = () => sender.status === 200 ? resolve(JSON.parse(sender.response)) : reject(new Error(sender.response));
    sender.onerror = () => reject(new Error('The computer does not answer.'));
    sender.onabort = () => reject(undefined);
    sender.send(file);
});

const failure = (file, error) => {
    const line = document.createElement('li');
    line.textContent = file.name + ': ' + error.message;
    $('failed').append(line);
};

const result = ({ waiting, known }) => [
    waiting && counted(waiting, 'file was sent and waits', 'files were sent and wait') + ' on the computer to be imported.',
    known && counted(known, 'was', 'were') + ' there already.',
].filter(Boolean).join(' ') || 'Nothing was sent.';

const send = async files => {
    if (!files.length || $('sending').open) return;
    const all = files.reduce((sum, file) => sum + file.size, 0) || 1;
    const count = { waiting: 0, known: 0 };
    let done = 0;
    $('failed').replaceChildren();
    $('stop').textContent = 'Stop';
    $('sending').showModal();
    for (const [at, file] of files.entries()) {
        $('sent').textContent = 'Sending ' + (at + 1) + ' of ' + files.length + ': ' + file.name;
        try {
            count[await post(file, sent => { $('bar').value = (done + sent) / all; })] += 1;
        } catch (error) {
            if (!error) break;
            failure(file, error);
        }
        done += file.size;
        $('bar').value = done / all;
    }
    sender = undefined;
    $('sent').textContent = result(count);
    $('stop').textContent = 'Close';
};

$('files').addEventListener('change', () => {
    const files = [...$('files').files];
    $('files').value = '';
    send(files);
});
$('choose').addEventListener('keydown', event => {
    if (event.key === 'Enter' || event.key === ' ') $('files').click();
});
$('again').addEventListener('click', fill);
$('stop').addEventListener('click', () => sender ? sender.abort() : $('sending').close());
$('sending').addEventListener('cancel', event => { if (sender) event.preventDefault(); });
addEventListener('beforeunload', event => { if (sender) event.preventDefault(); });
addEventListener('dragover', event => event.preventDefault());
addEventListener('drop', event => {
    event.preventDefault();
    send([...event.dataTransfer.files]);
});

// The first look.

const choice = (name, value, count) => new Option(name + ' (' + count.toLocaleString() + ')', new URLSearchParams(value));

const group = (name, options) => {
    if (!options.length) return [];
    const under = document.createElement('optgroup');
    under.label = name;
    under.append(...options);
    return [under];
};

const list = told => {
    document.title = told.library || 'Photos';
    $('among').append(
        choice('Favourites', { favourites: 1 }, told.favourites),
        ...group('Albums', told.albums.map(([name, count]) => choice(name, { album: name }, count))),
        ...group('People', told.people.map(([name, count]) => choice(name, { person: name }, count))),
        ...group('Years', told.years.map(([year, count]) => choice(String(year), { year }, count))),
    );
};

const restore = () => {
    const asked = new URLSearchParams(location.hash.slice(1));
    $('words').value = asked.get('q') || '';
    asked.delete('q');
    $('among').value = asked.toString();
    if ($('among').selectedIndex < 0) $('among').value = '';
};

$('search').addEventListener('submit', event => {
    event.preventDefault();
    $('words').blur();
    start();
});
$('words').addEventListener('search', () => { if (!$('words').value) start(); });
$('among').addEventListener('change', start);
new IntersectionObserver(seen => { if (seen.some(end => end.isIntersecting) && round) fill(); }, { rootMargin: '1500px' }).observe($('end'));
ask('/api/lists').then(list).catch(() => {}).then(restore).then(start);
