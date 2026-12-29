//! Gathering faces into people: faces that look alike enough go together.

use rayon::prelude::*;

use crate::Signature;

/// The fewest groups compared on one thread: sharing out less work than
/// this takes longer than doing it.
const FEWEST: usize = 1024;

/// Groups of faces that look like one person each, as indexes into
/// `signatures`, largest group first. Each face joins the group whose
/// middle it is most like, if at least `alike`, or starts its own.
#[must_use]
pub fn groups(signatures: &[Signature], alike: f32) -> Vec<Vec<usize>> {
    let mut groups: Vec<Group> = Vec::new();
    for (at, signature) in signatures.iter().enumerate() {
        let best = most_alike(&groups, signature).filter(|(score, _)| *score >= alike);
        match best.and_then(|(_, best)| groups.get_mut(best)) {
            Some(group) => group.add(at, signature),
            None => groups.push(Group::new(at, signature)),
        }
    }
    let mut found: Vec<Vec<usize>> = groups.into_iter().map(|group| group.members).collect();
    found.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found
}

/// How alike the face and the group most like it are, and which group that
/// is: the last of those equally alike.
fn most_alike(groups: &[Group], face: &Signature) -> Option<(f32, usize)> {
    let size = face.dot(face);
    let score = |group: &Group| face.similarity_sized(size, (&group.middle, group.size));
    let scores = groups.par_iter().enumerate().with_min_len(FEWEST);
    scores
        .map(|(at, group)| (score(group), at))
        .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
}

/// A group and its middle, kept as a running sum so adding a face costs
/// the same however big the group is.
struct Group {
    members: Vec<usize>,
    sum: Vec<f32>,
    middle: Signature,
    /// The middle's dot product with itself.
    size: i32,
}

impl Group {
    fn new(at: usize, signature: &Signature) -> Self {
        let (sum, middle) = (signature.unit(), signature.clone());
        Self { members: vec![at], sum, size: middle.dot(&middle), middle }
    }

    fn add(&mut self, at: usize, signature: &Signature) {
        self.members.push(at);
        for (total, value) in self.sum.iter_mut().zip(signature.unit()) {
            *total += value;
        }
        if let Some(middle) = Signature::new(&self.sum) {
            self.size = middle.dot(&middle);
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
    fn a_face_joins_the_group_most_like_it_among_thousands() {
        let strangers = (0..3000_u16).map(|n| Signature::made_up(f32::from(n)).expect("signature"));
        let face = towards(7, 0.0);
        let mut faces: Vec<Signature> = strangers.collect();
        faces.splice(2000..2000, [face.clone()]);
        faces.push(face);
        let found = groups(&faces, 0.999_99);
        assert!(found.contains(&vec![2000, 3001]), "{:?}", found.first());
    }

    #[test]
    fn the_nearest_person_must_be_alike_enough() {
        let people = [("Ada", towards(0, 0.0)), ("Bo", towards(9, 0.0))];
        assert_eq!(nearest(&towards(9, 0.3), &people, 0.5), Some(&"Bo"));
        assert_eq!(nearest(&towards(50, 0.0), &people, 0.5), None);
    }
}
