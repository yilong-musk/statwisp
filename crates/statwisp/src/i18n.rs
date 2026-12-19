use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/labels.rs"));

#[derive(Clone, Copy, Debug, Default, Deserialize, serde::Serialize, PartialEq, Eq)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
}

impl Language {
    pub const ALL: [Self; 3] = [
        Self::English,
        Self::SimplifiedChinese,
        Self::TraditionalChinese,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SimplifiedChinese => "zh-CN",
            Self::TraditionalChinese => "zh-TW",
        }
    }

    pub fn labels(self) -> &'static Labels {
        match self {
            Self::English => &EN,
            Self::SimplifiedChinese => &ZH_CN,
            Self::TraditionalChinese => &ZH_TW,
        }
    }
}
