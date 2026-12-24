use super::*;

fn doorway(code: &str) -> Doorway {
    Doorway { code: code.into(), ..Doorway::default() }
}

fn open() -> Home {
    let mut home = Home::default();
    assert_eq!(home.on(Msg::Switch(true)).0, Some(Cmd::Open(String::new())));
    assert_eq!(home.on(Msg::Opened(Ok(doorway("abcdefgh")))).0, Some(Cmd::Show));
    home
}

#[test]
fn nothing_is_open_until_it_is_switched_on_and_then_each_time() {
    assert_eq!(Home::default().start(), None);
    let home = open();
    assert_eq!(home.door, Door::Open(doorway("abcdefgh")));
    assert_eq!(home.start(), Some(Cmd::Open("abcdefgh".into())), "with the same code");
}

#[test]
fn switching_off_shuts_the_door_even_while_it_opens() {
    let mut home = open();
    assert_eq!(home.on(Msg::Switch(false)).0, Some(Cmd::Shut));
    assert_eq!((home.start(), &home.door), (None, &Door::Shut));
    assert_eq!(home.on(Msg::Opened(Ok(doorway("abcdefgh")))).0, Some(Cmd::Shut));
    assert_eq!(home.door, Door::Shut);
    assert_eq!(home.on(Msg::NewCode).0, None, "no code without a door");
}

#[test]
fn a_new_code_takes_the_place_of_the_old() {
    let mut home = open();
    assert_eq!(home.on(Msg::NewCode).0, Some(Cmd::Open(String::new())));
    let _shown = home.on(Msg::Opened(Ok(doorway("newcodes"))));
    assert_eq!(home.code, "newcodes");
    assert_eq!(home.on(Msg::Opened(Err("in use".into()))).0, None);
    assert_eq!((home.door, home.code.as_str()), (Door::Stuck("in use".into()), "newcodes"));
}

#[test]
fn what_is_sent_is_counted_and_told_once() {
    let mut home = open();
    assert_eq!(home.on(Msg::Import).0, None, "nothing waits");
    let Effect::Say(said) = home.on(Msg::Waiting(1)).1 else { panic!("told") };
    assert_eq!(said, "1 file sent from a phone waits to be imported.");
    assert_eq!(home.on(Msg::Waiting(1)).1, Effect::None, "no more than before");
    assert_eq!(home.on(Msg::Ask).0, Some(Cmd::Count));
    assert_eq!(home.on(Msg::Waiting(3)).1, Effect::None, "the dialog says so");
    assert_eq!(told(home.waiting), "3 files sent from phones wait to be imported.");
    assert_eq!(home.on(Msg::Looked).0, Some(Cmd::Show));
}

#[test]
fn what_waits_is_gathered_then_imported() {
    let mut home = open();
    let _told = (home.on(Msg::Ask), home.on(Msg::Waiting(2)));
    assert_eq!(home.on(Msg::Import).0, Some(Cmd::Gather));
    assert_eq!(home.on(Msg::Gathered(Ok("/sent".into()))).1, Effect::Import("/sent".into()));
    assert!(!home.asking, "the import takes the dialog's place");
    let Effect::Say(why) = home.on(Msg::Gathered(Err("full".into()))).1 else { panic!("told") };
    assert_eq!(why, "Could not take in what phones sent: full");
    assert_eq!(
        (home.on(Msg::Close).0, told(0).as_str()),
        (None, "Nothing sent from a phone waits.")
    );
}
