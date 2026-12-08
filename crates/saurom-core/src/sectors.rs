use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Es,
    En,
    Zh,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Es, Lang::En, Lang::Zh];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
            Lang::Zh => "zh",
        }
    }

    pub fn parse(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    WorldBank,
    Who,
}

impl Source {
    pub fn code(self) -> &'static str {
        match self {
            Source::WorldBank => "world_bank",
            Source::Who => "who",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Text {
    pub es: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
}

impl Text {
    pub fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Es => self.es,
            Lang::En => self.en,
            Lang::Zh => self.zh,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Indicator {
    pub code: &'static str,
    pub source: Source,
    pub name: Text,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Sector {
    pub id: &'static str,
    pub name: Text,
    pub indicators: &'static [Indicator],
}

const fn t(es: &'static str, en: &'static str, zh: &'static str) -> Text {
    Text { es, en, zh }
}

const fn wb(code: &'static str, name: Text, unit: &'static str) -> Indicator {
    Indicator {
        code,
        source: Source::WorldBank,
        name,
        unit,
    }
}

pub static SECTORS: &[Sector] = &[
    Sector {
        id: "defense",
        name: t("Defensa", "Defense", "国防"),
        indicators: &[
            wb(
                "MS.MIL.XPND.GD.ZS",
                t(
                    "Gasto militar (% del PIB)",
                    "Military expenditure (% of GDP)",
                    "军费开支（占GDP百分比）",
                ),
                "%",
            ),
            wb(
                "MS.MIL.XPND.CD",
                t(
                    "Gasto militar (US$ actuales)",
                    "Military expenditure (current US$)",
                    "军费开支（现价美元）",
                ),
                "US$",
            ),
            wb(
                "MS.MIL.TOTL.P1",
                t(
                    "Personal de fuerzas armadas",
                    "Armed forces personnel",
                    "武装部队人员",
                ),
                "personas",
            ),
        ],
    },
    Sector {
        id: "health",
        name: t("Salud", "Health", "医疗卫生"),
        indicators: &[
            wb(
                "SH.XPD.CHEX.GD.ZS",
                t(
                    "Gasto en salud (% del PIB)",
                    "Health expenditure (% of GDP)",
                    "卫生支出（占GDP百分比）",
                ),
                "%",
            ),
            wb(
                "SH.DYN.MORT",
                t(
                    "Mortalidad menores de 5 años (por 1.000)",
                    "Under-5 mortality (per 1,000)",
                    "五岁以下儿童死亡率（每千人）",
                ),
                "‰",
            ),
            Indicator {
                code: "WHOSIS_000001",
                source: Source::Who,
                name: t(
                    "Esperanza de vida al nacer (OMS)",
                    "Life expectancy at birth (WHO)",
                    "出生时预期寿命（世卫组织）",
                ),
                unit: "años",
            },
        ],
    },
    Sector {
        id: "education",
        name: t("Educación", "Education", "教育"),
        indicators: &[
            wb(
                "SE.XPD.TOTL.GD.ZS",
                t(
                    "Gasto en educación (% del PIB)",
                    "Education expenditure (% of GDP)",
                    "教育支出（占GDP百分比）",
                ),
                "%",
            ),
            wb(
                "SE.TER.ENRR",
                t(
                    "Matrícula terciaria (% bruto)",
                    "Tertiary enrollment (% gross)",
                    "高等教育入学率（毛入学率）",
                ),
                "%",
            ),
            wb(
                "SE.ADT.LITR.ZS",
                t(
                    "Alfabetización adultos (%)",
                    "Adult literacy rate (%)",
                    "成人识字率（%）",
                ),
                "%",
            ),
        ],
    },
    Sector {
        id: "agriculture",
        name: t("Agricultura", "Agriculture", "农业"),
        indicators: &[
            wb(
                "NV.AGR.TOTL.ZS",
                t(
                    "Agricultura, valor agregado (% del PIB)",
                    "Agriculture, value added (% of GDP)",
                    "农业增加值（占GDP百分比）",
                ),
                "%",
            ),
            wb(
                "AG.YLD.CREL.KG",
                t(
                    "Rendimiento de cereales (kg/ha)",
                    "Cereal yield (kg/ha)",
                    "谷物产量（公斤/公顷）",
                ),
                "kg/ha",
            ),
            wb(
                "AG.LND.AGRI.ZS",
                t(
                    "Tierra agrícola (% del territorio)",
                    "Agricultural land (% of land area)",
                    "农业用地（占土地面积百分比）",
                ),
                "%",
            ),
        ],
    },
    Sector {
        id: "automation",
        name: t("Automatización", "Automation", "自动化"),
        indicators: &[
            wb(
                "GB.XPD.RSDV.GD.ZS",
                t(
                    "Gasto en I+D (% del PIB)",
                    "R&D expenditure (% of GDP)",
                    "研发支出（占GDP百分比）",
                ),
                "%",
            ),
            wb(
                "TX.VAL.TECH.MF.ZS",
                t(
                    "Exportaciones de alta tecnología (% manufacturas)",
                    "High-tech exports (% of manufactured)",
                    "高科技出口（占制成品出口百分比）",
                ),
                "%",
            ),
            wb(
                "IT.NET.USER.ZS",
                t(
                    "Usuarios de Internet (% población)",
                    "Internet users (% of population)",
                    "互联网用户（占人口百分比）",
                ),
                "%",
            ),
        ],
    },
];

pub fn find_sector(id: &str) -> Option<&'static Sector> {
    SECTORS.iter().find(|s| s.id == id)
}

pub fn all_indicators() -> impl Iterator<Item = (&'static Sector, &'static Indicator)> {
    SECTORS
        .iter()
        .flat_map(|s| s.indicators.iter().map(move |i| (s, i)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn indicator_codes_are_unique() {
        let mut seen = HashSet::new();
        for (_, i) in all_indicators() {
            assert!(seen.insert(i.code), "duplicate indicator {}", i.code);
        }
    }

    #[test]
    fn five_sectors_with_translations() {
        assert_eq!(SECTORS.len(), 5);
        for (s, i) in all_indicators() {
            for lang in Lang::ALL {
                assert!(!s.name.get(lang).is_empty());
                assert!(!i.name.get(lang).is_empty());
            }
        }
    }
}
