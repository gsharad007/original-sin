//! Whether the phones at home may look at the library, and the code they
//! were given, which lasts so that none of them has to be let in again.

use crate::app::home::Home;

const ON: &str = "home-web";
const CODE: &str = "home-web-code";

pub(super) fn read(get: impl Fn(&str) -> Option<String>) -> Home {
    let on = get(ON).as_deref() == Some("on");
    Home { on, code: get(CODE).unwrap_or_default(), ..Home::default() }
}

pub(super) fn pairs(home: &Home) -> [(&'static str, String); 2] {
    [(ON, if home.on { "on" } else { "off" }.to_owned()), (CODE, home.code.clone())]
}

#[cfg(test)]
mod tests {
    use crate::settings::{app_pairs, restore_app};

    #[test]
    fn the_switch_and_the_code_survive_a_round_trip() {
        let mut app = restore_app(|_| None);
        assert!(!app.home.on, "off unless asked");
        (app.home.on, app.home.code) = (true, "abcdefgh".into());
        let stored = app_pairs(&app);
        let get = |key: &str| {
            let kept = stored.iter().find(|(name, _)| *name == key);
            kept.map(|(_, text)| text.clone())
        };
        let back = restore_app(get).home;
        assert_eq!((back.on, back.code.as_str()), (true, "abcdefgh"));
    }
}
