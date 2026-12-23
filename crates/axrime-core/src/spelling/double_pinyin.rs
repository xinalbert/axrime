use super::PinyinLayout;

struct Layout {
    retroflex: [u8; 3],
    // Each space-separated entry is a final followed by its keyboard key.
    finals: &'static str,
    // Each group encodes the corresponding syllable in ZERO_ORDER. A group can list aliases.
    zero: &'static str,
    additional: &'static [(&'static str, u8)],
}

const ZERO_ORDER: [&str; 12] = [
    "a", "ai", "an", "ang", "ao", "e", "ei", "en", "eng", "er", "o", "ou",
];
const O_PREFIX: &str = "oa/aa ol/al oj/aj oh/ah ok/ak oe/ee oz/ez of/ef og/eg or/er oo ob/ou";

impl Layout {
    fn keys_for<'a>(&'a self, name: &'a str) -> impl Iterator<Item = u8> + 'a {
        self.finals
            .split_ascii_whitespace()
            .filter_map(move |entry| {
                let key = entry.as_bytes().split_last()?;
                (key.1 == name.as_bytes()).then_some(*key.0)
            })
            .chain(
                self.additional
                    .iter()
                    .filter_map(move |&(final_, key)| (final_ == name).then_some(key)),
            )
    }

    fn get(layout: PinyinLayout) -> Option<Self> {
        let (retroflex, finals, zero, additional): (_, _, _, &[_]) = match layout {
            PinyinLayout::Ziranma => (
                *b"viu",
                "aa ail anj angh aok ee eiz enf engg ii iaw ianm iangd iaoc iex inn ingy iongs iuq oo ongs oub uu uaw uaiy uanr uangd uet uiv unp uoo vv vet",
                "aa ai/al an/aj ah ao/ak ee ei/ez en/ef eg er oo ou/ob",
                &[],
            ),
            PinyinLayout::Microsoft => (
                *b"viu",
                "aa ail anj angh aok ee eiz enf engg ii iaw ianm iangd iaoc iex inn ing; iongs iuq oo ongs oub uu uaw uaiy uanr uangd uet uiv unp uoo vy vet",
                O_PREFIX,
                &[("ue", b'v'), ("ve", b'v')],
            ),
            PinyinLayout::Sogou => (
                *b"viu",
                "aa ail anj angh aok ee eiz enf engg ii iaw ianm iangd iaoc iex inn ing; iongs iuq oo ongs oub uu uaw uaiy uanr uangd uet uiv unp uoo vy vet",
                O_PREFIX,
                &[],
            ),
            PinyinLayout::Abc => (
                *b"aev",
                "aa ail anj angh aok ee eiq enf engg ii iad ianw iangt iaoz iex inc ingy iongs iur oo ongs oub uu uad uaic uanp uangt uem uim unn uoo vv vem",
                "oa ol oj oh ok oe oq of og or oo ob",
                &[],
            ),
            PinyinLayout::Xiaolang => (
                *b"eiv",
                "aa aik anj angh aos ee eiw enm engn ii iak ianf iangm iaoc iep ind ingv iongj iut oo ongl our uu uaf uaiv uang uangz ueb uid uny uoo vx veb",
                "aa ai an ah ao uu ui un un ur oo ou",
                &[("u", b'x'), ("vn", b'y')],
            ),
            PinyinLayout::Shoudao => (
                *b"vie",
                "aa ail anj angy aod ee eim enk engf ii iak iann iangx iaop ier inc ingg iongh iuq oo ongh ous uu uaw uaig uant uangx uel uiv unz uoo vv veb",
                "aa ai an ay ao ue ui en uf er oo ou",
                &[],
            ),
            PinyinLayout::Jiajia => (
                *b"vui",
                "aa ais anf angg aod ee eiw enr engt ii iab ianj iangh iaok iem inl ingq iongy iun oo ongy oup uu uab uaix uanc uangh uex uiv unz uoo vv vex",
                "aa/oa as/os af/of ag/og ad/od ee/oe ew/ow er/or et/ot eq/oq oo op",
                &[],
            ),
            PinyinLayout::Ziguang => (
                *b"uai",
                "aa aip anr angs aoq ee eik enw engt erj ii iax ianf iangg iaob ied iny ing; iongh iuj oo ongh ouz uu uax uaiy uanl uangg uen uin unm uoo vv ven",
                "oa op or os oq oe ok ow ot oj oo oz",
                &[],
            ),
            _ => return None,
        };
        Some(Self {
            retroflex,
            finals,
            zero,
            additional,
        })
    }
}

pub(super) fn codes(layout: PinyinLayout, syllable: &str) -> Vec<[u8; 2]> {
    let Some(layout) = Layout::get(layout) else {
        return Vec::new();
    };
    if let Some(position) = ZERO_ORDER.iter().position(|&zero| zero == syllable) {
        return layout
            .zero
            .split_ascii_whitespace()
            .nth(position)
            .unwrap()
            .split('/')
            .map(|code| code.as_bytes().try_into().unwrap())
            .collect();
    }
    let (initial, final_) = if let Some(final_) = syllable.strip_prefix("zh") {
        (layout.retroflex[0], final_)
    } else if let Some(final_) = syllable.strip_prefix("ch") {
        (layout.retroflex[1], final_)
    } else if let Some(final_) = syllable.strip_prefix("sh") {
        (layout.retroflex[2], final_)
    } else {
        let Some(&initial) = syllable.as_bytes().first() else {
            return Vec::new();
        };
        if !b"bpmfdtnlgkhjqxrzcswy".contains(&initial) {
            return Vec::new();
        }
        (initial, &syllable[1..])
    };
    let mut codes = Vec::new();
    codes.extend(layout.keys_for(final_).map(|key| [initial, key]));
    if final_ == "u" && b"jqxy".contains(&initial) {
        // Preserve an existing reading on the same key, for example Microsoft's jv (jue).
        for umlaut in layout.keys_for("v") {
            if ![
                "uan", "ue", "un", "ing", "iong", "iu", "iao", "ian", "in", "ie", "iang", "ia",
            ]
            .iter()
            .any(|name| layout.keys_for(name).any(|key| key == umlaut))
            {
                codes.push([initial, umlaut]);
            }
        }
    }
    codes.sort_unstable();
    codes.dedup();
    codes
}
