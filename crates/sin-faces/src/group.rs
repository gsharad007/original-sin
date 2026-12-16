//! Gathering faces into people: faces that look alike enough go together.

use crate::Signature;

/// Groups of faces that look like one person each, as indexes into
/// `signatures`, largest group first. Each face joins the group whose
/// middle it is most like, if at least `alike`, or starts its own.
#[must_use]
pub fn groups(signatures: &[Signature], alike: f32) -> Vec<Vec<usize>> {
    let mut groups: Vec<Group> = Vec::new();
    for (at, signature) in signatures.iter().enumerate() {
        let best = groups
            .iter_mut()
            .map(|group| (group.middle.similarity(signature), group))
            .filter(|(score, _)| *score >= alike)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, group)) => group.add(at, signature),
            None => groups.push(Group::new(at, signature)),
        }
    }
    let mut found: Vec<Vec<usize>> = groups.into_iter().map(|group| group.members).collect();
    found.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found
}

/// A group and its middle, kept as a running sum so adding a face costs
/// the same however big the group is.
struct Group {
    members: Vec<usize>,
    sum: Vec<f32>,
    middle: Signature,
}

impl Group {
    fn new(at: usize, signature: &Signature) -> Self {
        Self { members: vec![at], sum: signature.unit(), middle: signature.clone() }
    }

    fn add(&mut self, at: usize, signature: &Signature) {
        self.members.push(at);
        for (total, value) in self.sum.iter_mut().zip(signature.unit()) {
            *total += value;
        }
        if let Some(middle) = Signature::new(&self.sum) {
            self.middle = middle;
        }
    }
}

/// Which of `people` the face looks most like, if any is at least `alike`.
pub fn nearest<'a, T>(face: &Signature, people: &'a [(T, Signature)], alike: f32) -> Option<&'a T> {
    people
        .iter()
        .map(|(person, signature)| (face.similarity(signature), person))
        .filter(|(score, _)| *score >= alike)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, person)| person)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A signature pointing mostly along one of 128 directions.
    fn towards(direction: usize, wobble: f32) -> Signature {
        let mut values = [0.0_f32; 128];
        values[direction] = 1.0;
        values[(direction + 1) % 128] = wobble;
        Signature::new(&values).expect("signature")
    }

    #[test]
    fn alike_faces_gather_and_the_largest_group_comes_first() {
        let faces = [towards(0, 0.1), towards(5, 0.0), towards(0, 0.2), towards(0, 0.0)];
        assert_eq!(groups(&faces, 0.5), [vec![0, 2, 3], vec![1]]);
        assert_eq!(groups(&faces, 1.1), [vec![0], vec![1], vec![2], vec![3]]);
        assert_eq!(groups(&[], 0.5), Vec::<Vec<usize>>::new());
    }

    #[test]
    fn the_nearest_person_must_be_alike_enough() {
        let people = [("Ada", towards(0, 0.0)), ("Bo", towards(9, 0.0))];
        assert_eq!(nearest(&towards(9, 0.3), &people, 0.5), Some(&"Bo"));
        assert_eq!(nearest(&towards(50, 0.0), &people, 0.5), None);
    }
}
