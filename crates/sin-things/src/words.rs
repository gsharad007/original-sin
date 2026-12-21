//! From the model's 1000 chances to words to search by.
//!
//! The class names are the ImageNet names as the OpenCV model zoo lists
//! them, with a few renamed where the name would mislead a search ("beach
//! wagon" is a car, "plane" a woodworking tool). Groups gather classes under
//! one plain word: the 118 breeds of dog under "dog", seashore and sandbar
//! under "beach".

use sin_cast::SaturatingFrom;

/// A word for what a photo shows, and how sure the model is, in percent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Seen {
    /// The word.
    pub word: String,
    /// How sure the model is that the photo shows it, from 0 to 100.
    pub sure: u8,
}

/// A class kept on its own needs at least this chance.
const CLASS_SURE: f32 = 0.3;
/// A group kept needs at least this chance across its classes.
const GROUP_SURE: f32 = 0.4;

const CLASSES: &str = include_str!("classes.txt");

/// Names that would mislead a search, by class.
const RENAMED: &[(usize, &str)] = &[
    (7, "rooster"),
    (260, "chow chow"),
    (263, "Pembroke corgi"),
    (264, "Cardigan corgi"),
    (332, "Angora rabbit"),
    (339, "horse"),
    (408, "amphibious vehicle"),
    (412, "dustbin"),
    (419, "sticking plaster"),
    (436, "station wagon"),
    (437, "lighthouse"),
    (458, "memorial plaque"),
    (468, "taxi"),
    (487, "mobile phone"),
    (517, "construction crane"),
    (528, "telephone"),
    (553, "filing cabinet"),
    (608, "jeans"),
    (612, "rickshaw"),
    (630, "loafer"),
    (638, "swimsuit"),
    (639, "swimsuit"),
    (673, "computer mouse"),
    (680, "baby bottle"),
    (707, "payphone"),
    (714, "guitar pick"),
    (717, "pickup truck"),
    (726, "woodworking tool"),
    (751, "race car"),
    (757, "camper van"),
    (769, "ruler"),
    (778, "weighing scale"),
    (800, "slot machine"),
    (836, "sunglasses"),
    (844, "light switch"),
    (847, "army tank"),
    (850, "teddy bear"),
    (881, "upright piano"),
    (882, "vacuum cleaner"),
    (897, "washing machine"),
    (916, "website"),
    (982, "bridegroom"),
    (986, "lady's slipper orchid"),
    (989, "rose hip"),
    (998, "ear of corn"),
    (999, "toilet paper"),
];

/// A run of classes, first to last.
type Span = (usize, usize);

const fn one(class: usize) -> Span {
    (class, class)
}

/// Plain words, each for the classes it gathers.
const GROUPS: &[(&str, &[Span])] = &[
    ("animal", &[(0, 397)]),
    ("fish", &[(0, 6), (389, 397)]),
    ("shark", &[(2, 4)]),
    ("bird", &[(7, 24), (80, 100), (127, 146)]),
    ("chicken", &[(7, 8)]),
    ("owl", &[one(24)]),
    ("parrot", &[(87, 90)]),
    ("duck", &[(97, 98)]),
    ("frog", &[(30, 32)]),
    ("turtle", &[(33, 37)]),
    ("lizard", &[(38, 48)]),
    ("snake", &[(52, 68)]),
    ("spider", &[(70, 77)]),
    ("crab", &[(118, 121), one(125)]),
    ("whale", &[(147, 148)]),
    ("dog", &[(151, 268)]),
    ("wolf", &[(269, 271)]),
    ("fox", &[(277, 280)]),
    ("cat", &[(281, 285)]),
    ("big cat", &[(286, 293)]),
    ("bear", &[(294, 297)]),
    ("insect", &[(300, 326)]),
    ("butterfly", &[(321, 326)]),
    ("rabbit", &[(330, 332)]),
    ("horse", &[one(339), one(603)]),
    ("pig", &[(341, 343)]),
    ("cattle", &[(345, 347)]),
    ("sheep", &[(348, 349)]),
    ("antelope", &[(351, 353)]),
    ("monkey", &[(365, 384)]),
    ("elephant", &[one(101), (385, 386)]),
    ("panda", &[(387, 388)]),
    ("car", CARS),
    ("truck", &[one(555), one(569), one(675), one(717), one(803), one(864), one(867)]),
    ("bus", &[one(654), one(779), one(874)]),
    ("train", &[one(466), one(547), one(565), one(705), one(820), one(829)]),
    ("boat", BOATS),
    ("plane", &[(404, 405), one(895), one(908)]),
    ("bicycle", &[one(444), one(671), one(870), one(880)]),
    ("motorbike", &[one(665), one(670)]),
    ("building", BUILDINGS),
    ("church", &[one(442), one(497), one(663)]),
    ("shop", &[one(415), one(424), one(454), one(467), one(582), one(788), one(860), one(865)]),
    ("bridge", &[one(821), one(839), one(888)]),
    ("monument", &[one(562), one(649), one(682), one(863), one(873)]),
    ("beach", &[(977, 978)]),
    ("sea", &[one(460), (976, 978)]),
    ("mountain", &[one(970), one(972), (979, 980)]),
    ("lake", &[one(975)]),
    ("snow", &[one(450), one(537), one(795), (802, 803)]),
    ("underwater", &[one(973), one(983)]),
    ("landscape", &[one(970), (972, 980)]),
    ("flower", &[(984, 986)]),
    ("mushroom", &[one(947), (991, 997)]),
    ("fruit", &[(948, 957)]),
    ("vegetable", &[(936, 946)]),
    ("food", &[(924, 965), one(987), one(998)]),
    ("drink", &[(440, 441), (503, 504), one(907), (966, 967), one(969)]),
    ("dessert", &[(927, 929)]),
    ("bread", &[(930, 932)]),
    ("sport", SPORTS),
    ("ball", &[(429, 430), one(522), one(574), one(722), one(768), one(805), one(852), one(890)]),
    ("music", INSTRUMENTS),
    ("guitar", &[one(402), one(546)]),
    ("piano", &[one(579), one(881)]),
    ("computer", &[one(508), one(527), one(590), one(620), one(664), one(673), one(782)]),
    ("phone", &[one(487), one(528), one(707)]),
    ("camera", &[one(732), one(759)]),
    ("television", &[one(598), one(851)]),
    ("baby", &[one(431), one(443), one(516), one(520), one(529), one(680)]),
    ("toy", &[one(417), one(611), one(723), one(850)]),
    ("furniture", FURNITURE),
    ("kitchen", KITCHEN),
    ("clothes", CLOTHES),
    ("hat", &[one(433), one(439), one(452), one(515), one(667), one(793), one(808)]),
    ("shoes", &[one(502), one(514), one(630), one(770), one(774)]),
    ("swimwear", &[one(445), (638, 639), one(842)]),
    ("christmas", &[one(496)]),
    ("halloween", &[one(607)]),
    ("wedding", &[one(982)]),
    ("graduation", &[one(400), one(667)]),
    ("book", &[(453, 454), one(917), one(921)]),
    ("camping", &[one(672), one(797)]),
    ("street", &[one(640), one(704), (919, 920)]),
    ("fence", &[one(489), one(716), one(912)]),
    ("clock", &[one(409), (530, 531), one(604), one(826), one(835), one(892)]),
];

const CARS: &[Span] = &[
    one(407),
    one(436),
    one(468),
    one(475),
    one(479),
    one(511),
    one(581),
    one(609),
    one(627),
    one(656),
    one(661),
    one(717),
    one(734),
    one(751),
    one(817),
];

const BOATS: &[Span] = &[
    one(403),
    one(472),
    one(484),
    one(510),
    one(554),
    one(576),
    one(625),
    one(628),
    one(694),
    one(724),
    one(780),
    one(814),
    one(833),
    one(871),
    one(913),
    one(914),
];

const BUILDINGS: &[Span] = &[
    one(415),
    (424, 425),
    one(437),
    one(442),
    one(449),
    one(454),
    one(467),
    one(483),
    (497, 498),
    one(500),
    one(538),
    one(580),
    one(582),
    one(624),
    one(660),
    one(663),
    one(668),
    one(698),
    one(727),
    one(743),
    one(762),
    one(788),
    one(832),
    one(853),
    one(858),
    one(860),
    one(865),
    one(900),
];

const SPORTS: &[Span] = &[
    one(416),
    (429, 430),
    one(522),
    one(560),
    one(574),
    one(602),
    one(702),
    one(722),
    one(752),
    one(768),
    one(805),
    one(852),
    one(890),
    one(981),
];

const INSTRUMENTS: &[Span] = &[
    (401, 402),
    one(420),
    one(432),
    one(486),
    one(494),
    one(513),
    one(541),
    one(546),
    one(558),
    one(566),
    one(577),
    one(579),
    (593, 594),
    (641, 642),
    (683, 684),
    one(687),
    one(699),
    one(776),
    one(822),
    one(875),
    one(881),
    one(889),
];

const FURNITURE: &[Span] = &[
    one(423),
    one(453),
    (492, 493),
    one(495),
    one(526),
    one(532),
    one(559),
    one(564),
    one(703),
    one(765),
    one(831),
    one(857),
    one(894),
];

const KITCHEN: &[Span] = &[
    one(469),
    one(521),
    one(534),
    one(544),
    one(567),
    one(618),
    one(647),
    one(651),
    one(659),
    one(760),
    one(813),
    one(827),
    one(849),
    one(859),
    one(909),
    one(910),
];

const CLOTHES: &[Span] = &[
    (399, 400),
    one(411),
    one(445),
    one(459),
    one(474),
    one(501),
    one(568),
    one(578),
    one(601),
    one(608),
    one(610),
    one(614),
    one(617),
    (638, 639),
    one(652),
    one(655),
    one(689),
    one(697),
    one(735),
    one(775),
    one(834),
    (841, 842),
    one(869),
    one(887),
    one(906),
];

/// The name of a class, as searched for.
#[must_use]
pub fn class_name(class: usize) -> Option<&'static str> {
    RENAMED
        .iter()
        .find(|(at, _)| *at == class)
        .map(|(_, name)| *name)
        .or_else(|| CLASSES.lines().nth(class))
}

/// Every plain word a group can give.
pub fn group_words() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().map(|(word, _)| *word)
}

/// The words for a picture from the model's chance for each class: the
/// classes it is fairly sure of, and the groups whose classes together it
/// is fairly sure of, surest first.
#[must_use]
pub fn words(chances: &[f32]) -> Vec<Seen> {
    if chances.len() != CLASSES.lines().count() {
        return Vec::new();
    }
    let classes = chances
        .iter()
        .enumerate()
        .filter_map(|(class, &chance)| Some((class_name(class)?, chance)));
    let groups = GROUPS.iter().map(|(word, spans)| (*word, chance_of(spans, chances)));
    let sure = classes.filter(|(_, chance)| *chance >= CLASS_SURE);
    let mut found: Vec<Seen> = sure
        .chain(groups.filter(|(_, chance)| *chance >= GROUP_SURE))
        .map(|(word, chance)| Seen { word: word.to_owned(), sure: percent(chance) })
        .collect();
    found.sort_by(|a, b| b.sure.cmp(&a.sure).then_with(|| a.word.cmp(&b.word)));
    let mut given = std::collections::HashSet::new();
    found.retain(|seen| given.insert(seen.word.clone()));
    found
}

/// The chance of any class in the spans; each class counts once.
fn chance_of(spans: &[Span], chances: &[f32]) -> f32 {
    let mut classes: Vec<usize> = spans.iter().flat_map(|&(first, last)| first..=last).collect();
    classes.sort_unstable();
    classes.dedup();
    classes.iter().filter_map(|&class| chances.get(class)).sum()
}

fn percent(chance: f32) -> u8 {
    u8::saturating_from((chance.clamp(0.0, 1.0) * 100.0).round())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn only(class: usize, chance: f32) -> Vec<f32> {
        (0..1000).map(|at| if at == class { chance } else { 0.0 }).collect()
    }

    fn words_of(chances: &[f32]) -> Vec<String> {
        words(chances).into_iter().map(|seen| seen.word).collect()
    }

    #[test]
    fn every_class_has_a_name_fit_to_keep() {
        assert_eq!(CLASSES.lines().count(), 1000);
        for class in 0..1000 {
            let name = class_name(class).expect("named");
            assert!(!name.is_empty() && !name.contains(['\t', '=', '\n']), "{class}: {name}");
        }
        assert!(class_name(1000).is_none());
        assert_eq!(class_name(436), Some("station wagon"));
    }

    #[test]
    fn groups_cover_real_classes_and_have_one_word_each() {
        let words: HashSet<&str> = group_words().collect();
        assert_eq!(words.len(), GROUPS.len());
        for (word, spans) in GROUPS {
            assert!(spans.iter().all(|&(first, last)| first <= last && last < 1000), "{word}");
        }
    }

    #[test]
    fn a_sure_class_gives_its_name_and_its_groups() {
        let mut chances = only(207, 0.9);
        chances[208] = 0.05;
        let seen = words(&chances);
        assert_eq!(seen[0], Seen { word: "animal".into(), sure: 95 });
        assert_eq!(words_of(&chances), ["animal", "dog", "golden retriever"]);
    }

    #[test]
    fn many_unsure_breeds_still_make_a_dog() {
        let mut chances = vec![0.0; 1000];
        for breed in [151, 152, 153, 154, 155] {
            chances[breed] = 0.12;
        }
        assert_eq!(words_of(&chances), ["animal", "dog"]);
    }

    #[test]
    fn unsure_answers_and_wrong_lengths_give_nothing() {
        assert_eq!(words(&only(978, 0.2)), Vec::<Seen>::new());
        assert_eq!(words(&[1.0; 10]), Vec::<Seen>::new());
    }

    #[test]
    fn a_word_is_given_once() {
        assert_eq!(words_of(&only(339, 0.8)), ["animal", "horse"]);
    }
}
