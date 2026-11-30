use std::fs::File;
use std::io::Write;
use std::str::FromStr;

use dirs::config_dir;
use figment::{
    Figment,
    providers::{Format, Serialized, Toml},
};
use rust_i18n::{locale, set_locale};
use serde::{Deserialize, Serialize};

use crate::{
    locale::Locales,
    scraper::ScraperImpl,
    themes::{PaletteWrapper, Themes},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub scraper: ScraperImpl,
    pub save_on_quit: bool,
    pub theme: Themes,
    pub palette: PaletteWrapper,
    pub locale: Locales,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scraper: ScraperImpl::default(),
            save_on_quit: true,
            theme: Themes::default(),
            palette: PaletteWrapper::default(),
            locale: Locales::from_str(&locale()).unwrap_or_default(),
        }
    }
}

impl Config {
    pub fn init() -> Self {
        let config_path = config_dir().unwrap_or_default().join("ani-link.toml");

        let config: Self = Figment::from(Serialized::defaults(Self::default()))
            .merge(Toml::file(config_path))
            .extract()
            .unwrap_or_default();

        config.save();

        set_locale(&config.locale.to_string().to_lowercase());

        config
    }

    pub fn save(&self) {
        let config_path = config_dir().map(|path| path.join("ani-link.toml"));
        let conf_str = toml::to_string(&self).ok();

        if let Some(path) = config_path
            && let Some(conf) = conf_str
        {
            File::create(path)
                .and_then(|mut file| file.write_all(conf.as_bytes()))
                .ok();
        }
    }

    pub fn theme(&self) -> iced::Theme {
        if matches!(self.theme, Themes::Custom) {
            iced::Theme::custom("custom", self.palette.0)
        } else {
            self.theme.into()
        }
    }
}
