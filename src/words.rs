//! The time in words, the way people say it in the system's language.

use std::sync::LazyLock;

use unicode_width::UnicodeWidthStr;

struct Language {
    /// Codes macOS has for it.
    codes: &'static [&'static str],
    /// From twelve to eleven.
    hours: [&'static str; 12],
    /// What midnight is called, where it isn't just twelve.
    midnight: Option<&'static str>,
    /// Every five minutes from the hour. `{h}` is the hour it is, and `{n}` the next one.
    fives: [&'static str; 12],
    just_past: &'static str,
    nearly: &'static str,
    /// What to put right once the hour is in place.
    fixes: &'static [(&'static str, &'static str)],
}

/// The first one is for everyone whose language isn't here.
static LANGUAGES: [Language; 10] = [
    Language {
        codes: &["en"],
        hours: [
            "twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
            "ten", "eleven",
        ],
        midnight: None,
        fives: [
            "{h} o’clock",
            "five past {h}",
            "ten past {h}",
            "quarter past {h}",
            "twenty past {h}",
            "twenty-five past {h}",
            "half past {h}",
            "twenty-five to {n}",
            "twenty to {n}",
            "quarter to {n}",
            "ten to {n}",
            "five to {n}",
        ],
        just_past: "just past ",
        nearly: "nearly ",
        fixes: &[],
    },
    Language {
        codes: &["de"],
        hours: [
            "zwölf", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun",
            "zehn", "elf",
        ],
        midnight: None,
        fives: [
            "{h} Uhr",
            "fünf nach {h}",
            "zehn nach {h}",
            "Viertel nach {h}",
            "zwanzig nach {h}",
            "fünf vor halb {n}",
            "halb {n}",
            "fünf nach halb {n}",
            "zwanzig vor {n}",
            "Viertel vor {n}",
            "zehn vor {n}",
            "fünf vor {n}",
        ],
        just_past: "kurz nach ",
        nearly: "gleich ",
        fixes: &[("eins Uhr", "ein Uhr")],
    },
    Language {
        codes: &["fr"],
        hours: [
            "midi",
            "une heure",
            "deux heures",
            "trois heures",
            "quatre heures",
            "cinq heures",
            "six heures",
            "sept heures",
            "huit heures",
            "neuf heures",
            "dix heures",
            "onze heures",
        ],
        midnight: Some("minuit"),
        fives: [
            "{h}",
            "{h} cinq",
            "{h} dix",
            "{h} et quart",
            "{h} vingt",
            "{h} vingt-cinq",
            "{h} et demie",
            "{n} moins vingt-cinq",
            "{n} moins vingt",
            "{n} moins le quart",
            "{n} moins dix",
            "{n} moins cinq",
        ],
        just_past: "juste après ",
        nearly: "presque ",
        fixes: &[
            ("midi et demie", "midi et demi"),
            ("minuit et demie", "minuit et demi"),
        ],
    },
    Language {
        codes: &["es"],
        hours: [
            "las doce",
            "la una",
            "las dos",
            "las tres",
            "las cuatro",
            "las cinco",
            "las seis",
            "las siete",
            "las ocho",
            "las nueve",
            "las diez",
            "las once",
        ],
        midnight: None,
        fives: [
            "{h}",
            "{h} y cinco",
            "{h} y diez",
            "{h} y cuarto",
            "{h} y veinte",
            "{h} y veinticinco",
            "{h} y media",
            "{n} menos veinticinco",
            "{n} menos veinte",
            "{n} menos cuarto",
            "{n} menos diez",
            "{n} menos cinco",
        ],
        just_past: "poco más de ",
        nearly: "casi ",
        fixes: &[],
    },
    Language {
        codes: &["it"],
        hours: [
            "le dodici",
            "l’una",
            "le due",
            "le tre",
            "le quattro",
            "le cinque",
            "le sei",
            "le sette",
            "le otto",
            "le nove",
            "le dieci",
            "le undici",
        ],
        midnight: None,
        fives: [
            "{h}",
            "{h} e cinque",
            "{h} e dieci",
            "{h} e un quarto",
            "{h} e venti",
            "{h} e venticinque",
            "{h} e mezza",
            "{n} meno venticinque",
            "{n} meno venti",
            "{n} meno un quarto",
            "{n} meno dieci",
            "{n} meno cinque",
        ],
        just_past: "poco dopo ",
        nearly: "quasi ",
        fixes: &[],
    },
    Language {
        codes: &["pt"],
        hours: [
            "doze", "uma", "duas", "três", "quatro", "cinco", "seis", "sete", "oito", "nove",
            "dez", "onze",
        ],
        midnight: None,
        fives: [
            "{h} horas",
            "{h} e cinco",
            "{h} e dez",
            "{h} e quinze",
            "{h} e vinte",
            "{h} e vinte e cinco",
            "{h} e meia",
            "vinte e cinco para as {n}",
            "vinte para as {n}",
            "quinze para as {n}",
            "dez para as {n}",
            "cinco para as {n}",
        ],
        just_past: "pouco mais de ",
        nearly: "quase ",
        fixes: &[("uma horas", "uma hora"), ("para as uma", "para a uma")],
    },
    Language {
        codes: &["nl"],
        hours: [
            "twaalf", "één", "twee", "drie", "vier", "vijf", "zes", "zeven", "acht", "negen",
            "tien", "elf",
        ],
        midnight: None,
        fives: [
            "{h} uur",
            "vijf over {h}",
            "tien over {h}",
            "kwart over {h}",
            "tien voor half {n}",
            "vijf voor half {n}",
            "half {n}",
            "vijf over half {n}",
            "tien over half {n}",
            "kwart voor {n}",
            "tien voor {n}",
            "vijf voor {n}",
        ],
        just_past: "iets na ",
        nearly: "bijna ",
        fixes: &[],
    },
    Language {
        codes: &["sv"],
        hours: [
            "tolv", "ett", "två", "tre", "fyra", "fem", "sex", "sju", "åtta", "nio", "tio", "elva",
        ],
        midnight: None,
        fives: [
            "klockan {h}",
            "fem över {h}",
            "tio över {h}",
            "kvart över {h}",
            "tjugo över {h}",
            "fem i halv {n}",
            "halv {n}",
            "fem över halv {n}",
            "tjugo i {n}",
            "kvart i {n}",
            "tio i {n}",
            "fem i {n}",
        ],
        just_past: "strax efter ",
        nearly: "nästan ",
        fixes: &[],
    },
    Language {
        codes: &["da"],
        hours: [
            "tolv", "et", "to", "tre", "fire", "fem", "seks", "syv", "otte", "ni", "ti", "elleve",
        ],
        midnight: None,
        fives: [
            "klokken {h}",
            "fem over {h}",
            "ti over {h}",
            "kvart over {h}",
            "tyve over {h}",
            "fem i halv {n}",
            "halv {n}",
            "fem over halv {n}",
            "tyve i {n}",
            "kvart i {n}",
            "ti i {n}",
            "fem i {n}",
        ],
        just_past: "kort efter ",
        nearly: "næsten ",
        fixes: &[],
    },
    Language {
        codes: &["nb", "no", "nn"],
        hours: [
            "tolv", "ett", "to", "tre", "fire", "fem", "seks", "sju", "åtte", "ni", "ti", "elleve",
        ],
        midnight: None,
        fives: [
            "klokken {h}",
            "fem over {h}",
            "ti over {h}",
            "kvart over {h}",
            "ti på halv {n}",
            "fem på halv {n}",
            "halv {n}",
            "fem over halv {n}",
            "ti over halv {n}",
            "kvart på {n}",
            "ti på {n}",
            "fem på {n}",
        ],
        just_past: "like etter ",
        nearly: "nesten ",
        fixes: &[],
    },
];

/// The system's language, or the first of the owner's other languages that is known here.
static SYSTEM: LazyLock<&Language> = LazyLock::new(|| {
    let preferred = objc2_foundation::NSLocale::preferredLanguages();
    pick(preferred.iter().map(|language| language.to_string()))
});

/// Columns of the longest time, with and without which side of it we are on.
static COLUMNS: LazyLock<[usize; 2]> = LazyLock::new(|| SYSTEM.columns());

pub fn time(hour: usize, minute: usize) -> String {
    SYSTEM.time(hour, minute)
}

/// The time without saying which side of it we are on, for when space is short.
pub fn plain(time: &str) -> &str {
    SYSTEM.plain(time)
}

pub fn columns() -> [usize; 2] {
    *COLUMNS
}

/// Takes languages such as `en-GB`, most wanted first.
fn pick(preferred: impl Iterator<Item = String>) -> &'static Language {
    let known = |language: String| {
        let code = language.split(['-', '_']).next()?.to_lowercase();
        LANGUAGES.iter().find(|l| l.codes.contains(&code.as_str()))
    };
    preferred.filter_map(known).next().unwrap_or(&LANGUAGES[0])
}

impl Language {
    /// The nearest five minutes, and which side of that it is.
    fn time(&self, hour: usize, minute: usize) -> String {
        let name = |hour: usize| match self.midnight {
            Some(midnight) if hour.is_multiple_of(24) => midnight,
            _ => self.hours[hour % 12],
        };
        let side = match minute % 5 {
            0 => "",
            1 | 2 => self.just_past,
            _ => self.nearly,
        };
        let fives = (minute + 2) / 5;
        // Nearly the next hour.
        let hour = hour + fives / 12;
        let mut time = self.fives[fives % 12]
            .replace("{h}", name(hour))
            .replace("{n}", name(hour + 1));
        for (from, to) in self.fixes {
            time = time.replace(from, to);
        }
        format!("{side}{time}")
    }

    fn plain<'a>(&self, time: &'a str) -> &'a str {
        let plain = time.strip_prefix(self.just_past);
        plain.or(time.strip_prefix(self.nearly)).unwrap_or(time)
    }

    fn columns(&self) -> [usize; 2] {
        let times = (0..24 * 60).map(|minute| self.time(minute / 60, minute % 60));
        times.fold([0, 0], |[full, plain], time| {
            [full.max(time.width()), plain.max(self.plain(&time).width())]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language(codes: &[&str]) -> &'static Language {
        pick(codes.iter().map(|code| code.to_string()))
    }

    fn check(code: &str, times: &[(usize, usize, &str)]) {
        for (hour, minute, words) in times {
            assert_eq!(language(&[code]).time(*hour, *minute), *words, "{code}");
        }
    }

    #[test]
    fn picks_the_first_known_language() {
        let code = |codes: &[&str]| language(codes).codes[0];
        assert_eq!(code(&["en-GB"]), "en");
        assert_eq!(code(&["pt-BR", "en-US"]), "pt");
        assert_eq!(code(&["nn-NO"]), "nb");
        assert_eq!(code(&["ja-JP", "fr-FR", "en"]), "fr");
        assert_eq!(code(&["ja-JP"]), "en");
        assert_eq!(code(&[]), "en");
    }

    #[test]
    fn english() {
        check(
            "en",
            &[
                (0, 0, "twelve o’clock"),
                (9, 2, "just past nine o’clock"),
                (9, 3, "nearly five past nine"),
                (13, 15, "quarter past one"),
                (13, 32, "just past half past one"),
                (13, 33, "nearly twenty-five to two"),
                (13, 55, "five to two"),
                (13, 56, "just past five to two"),
                (13, 58, "nearly two o’clock"),
                (23, 59, "nearly twelve o’clock"),
            ],
        );
    }

    #[test]
    fn other_languages() {
        check(
            "de",
            &[
                (13, 0, "ein Uhr"),
                (13, 5, "fünf nach eins"),
                (14, 31, "kurz nach halb drei"),
                (12, 30, "halb eins"),
                (12, 58, "gleich ein Uhr"),
            ],
        );
        check(
            "fr",
            &[
                (12, 30, "midi et demi"),
                (23, 45, "minuit moins le quart"),
                (23, 58, "presque minuit"),
                (11, 50, "midi moins dix"),
                (14, 30, "deux heures et demie"),
                (1, 1, "juste après une heure"),
            ],
        );
        check(
            "es",
            &[
                (12, 45, "la una menos cuarto"),
                (14, 3, "casi las dos y cinco"),
            ],
        );
        check(
            "it",
            &[(13, 30, "l’una e mezza"), (14, 40, "le tre meno venti")],
        );
        check(
            "pt",
            &[
                (13, 0, "uma hora"),
                (12, 40, "vinte para a uma"),
                (14, 40, "vinte para as três"),
                (14, 1, "pouco mais de duas horas"),
            ],
        );
        check(
            "nl",
            &[(14, 20, "tien voor half drie"), (12, 30, "half één")],
        );
        check("sv", &[(14, 25, "fem i halv tre"), (14, 0, "klockan två")]);
        check("da", &[(14, 40, "tyve i tre"), (13, 0, "klokken et")]);
        check(
            "nb",
            &[(14, 20, "ti på halv tre"), (14, 45, "kvart på tre")],
        );
    }

    #[test]
    fn every_time_is_complete() {
        for language in &LANGUAGES {
            for minute in 0..24 * 60 {
                let time = language.time(minute / 60, minute % 60);
                assert!(!time.contains(['{', '}']), "{time}");
                // Plain is what it says at the nearest five minutes.
                let nearest = (minute + 2) / 5 * 5 % (24 * 60);
                let nearest = language.time(nearest / 60, nearest % 60);
                assert_eq!(language.plain(&time), nearest);
            }
        }
        assert_eq!(LANGUAGES[0].columns(), [33, 23]);
    }
}
