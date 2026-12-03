use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Character {
    #[default]
    CaptainFemale,
    CaptainMale,
    CaptainRobot,
    SodashitsuIcon,
}

pub const ARTWORKS: [(Character, &str, &str); 4] = [
    (Character::CaptainFemale, "captain-female", "女性船長"),
    (Character::CaptainMale, "captain-male", "男性船長"),
    (Character::CaptainRobot, "captain-robot", "ロボット船長"),
    (
        Character::SodashitsuIcon,
        "sodashitsu-icon",
        "操舵室アイコン",
    ),
];

impl Character {
    pub fn parse(id: &str) -> Option<Self> {
        ARTWORKS
            .iter()
            .find(|(_, value, _)| *value == id)
            .map(|(character, _, _)| *character)
    }
}
