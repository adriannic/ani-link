use std::sync::{Arc, atomic::AtomicUsize};

use reqwest::Client;
use tokio::{runtime::Handle, task::JoinHandle};

use crate::scraper::{ScraperImpl, anime::Anime};

pub enum ListQueryState {
    Obtaining(JoinHandle<Vec<Anime>>, Arc<AtomicUsize>),
    Obtained(Vec<Anime>, Arc<AtomicUsize>),
}

impl Default for ListQueryState {
    fn default() -> Self {
        Self::Obtained(vec![], Arc::new(AtomicUsize::new(0)))
    }
}

impl ListQueryState {
    pub fn spawn(scraper: ScraperImpl, client: Client) -> Self {
        let progress = Arc::new(AtomicUsize::new(0));
        let progress2 = progress.clone();
        Self::Obtaining(
            tokio::spawn(async move {
                scraper
                    .try_search(&client, progress)
                    .await
                    .unwrap_or_default()
            }),
            progress2,
        )
    }

    pub fn get_list(self) -> Vec<Anime> {
        match self {
            Self::Obtaining(handle, ..) => Handle::current().block_on(handle).unwrap_or_default(),
            Self::Obtained(list, ..) => list,
        }
    }
}
