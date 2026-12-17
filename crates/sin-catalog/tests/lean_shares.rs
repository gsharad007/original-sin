//! Replays the shared-album vectors the Lean model writes (`proofs/shares.txt`)
//! through `Share::plan` and `Shares::merge`.

#![expect(
    clippy::indexing_slicing,
    reason = "a vector line that is too short stops the test, as a broken expectation does"
)]

use std::collections::BTreeSet;

use sin_catalog::Shares;
use sin_catalog::shares::{Member, Plan, Sent, Share};

const VECTORS: &str = include_str!("../../../proofs/shares.txt");

fn named(prefix: char, number: &str) -> String {
    format!("{prefix}{number}")
}

fn number(name: &str) -> u32 {
    name.get(1..).and_then(|digits| digits.parse().ok()).unwrap_or(u32::MAX)
}

/// The items of a comma-separated list, each split at its colons.
fn items(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split(',').filter(|item| !item.is_empty()).map(|item| item.split(':').collect())
}

fn share(text: &str) -> Share {
    let parts: Vec<&str> = text.split('/').collect();
    let mut share = Share::default();
    for sent in items(parts[0]) {
        let copy = Sent { id: named('d', sent[1]), look: named('l', sent[2]) };
        share.sent.insert(named('k', sent[0]), copy);
    }
    for received in items(parts[1]) {
        share.received.insert(named('d', received[0]), named('k', received[1]));
    }
    share.stale = items(parts[2]).map(|id| named('d', id[0])).collect();
    share
}

/// Names as their numbers, in order, as the model writes them.
fn numbers<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let mut numbers: Vec<u32> = names.map(|name| number(name)).collect();
    numbers.sort_unstable();
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

fn encode_share(share: &Share) -> String {
    let mut sent: Vec<(u32, u32, u32)> =
        share.sent.iter().map(|(key, c)| (number(key), number(&c.id), number(&c.look))).collect();
    sent.sort_unstable();
    let mut received: Vec<(u32, u32)> =
        share.received.iter().map(|(id, key)| (number(id), number(key))).collect();
    received.sort_unstable();
    let sent: Vec<String> = sent.iter().map(|(k, i, l)| format!("{k}:{i}:{l}")).collect();
    let received: Vec<String> = received.iter().map(|(i, k)| format!("{i}:{k}")).collect();
    format!("{}/{}/{}", sent.join(","), received.join(","), numbers(share.stale.iter()))
}

fn encode_plan(plan: &Plan) -> String {
    let lists = [&plan.send, &plan.remove, &plan.fetch];
    lists.map(|list| numbers(list.iter())).join("|")
}

/// `a` merged with `b`, as the sync conflicts are merged.
fn merged(a: Share, b: Share) -> Share {
    let (mut ours, mut theirs) = (Shares::default(), Shares::default());
    ours.set("album", a);
    theirs.set("album", b);
    ours.merge(theirs);
    ours.get("album").cloned().unwrap_or_default()
}

fn replay(line: &str) -> Result<(), String> {
    let fields: Vec<&str> = line.split('|').collect();
    let (a, b) = (share(fields[0]), share(fields[1]));
    let members: Vec<Member> = items(fields[2])
        .map(|m| Member { key: named('k', m[0]), look: named('l', m[1]) })
        .collect();
    let there: BTreeSet<String> = items(fields[3]).map(|id| named('d', id[0])).collect();
    let merged = merged(a.clone(), b);
    let got = [
        encode_plan(&a.plan(&members, &there)),
        encode_share(&merged),
        encode_plan(&merged.plan(&members, &there)),
    ]
    .join("|");
    let want = fields[4..].join("|");
    (got == want).then_some(()).ok_or_else(|| format!("{line}\n  want {want}\n  got  {got}"))
}

#[test]
fn shared_albums_plan_and_merge_as_the_model_does() {
    let lines = VECTORS.lines().filter(|line| !line.starts_with('#'));
    let failures: Vec<String> = lines.filter_map(|line| replay(line).err()).collect();
    assert_eq!(VECTORS.lines().count(), 2001, "every vector is read");
    assert!(failures.is_empty(), "{} vectors differ:\n{}", failures.len(), failures.join("\n"));
}
