use iced::futures::{StreamExt, stream};
use itertools::Itertools;
use log::error;
use rayon::prelude::*;
use regex::Regex;
use reqwest::Client;
use std::{
    error::Error,
    process::exit,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::time::timeout;

use super::{Scraper, anime::Anime};

const LETTERS: &str = "0ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const PAGES: i32 = 15;

pub struct AnimeAv1Scraper;

impl Scraper for AnimeAv1Scraper {
    async fn try_search(
        client: &Client,
        progress: Arc<AtomicUsize>,
    ) -> Result<Vec<Anime>, Box<dyn Error>> {
        let urls = (1..=PAGES)
            .cartesian_product(LETTERS.chars())
            .par_bridge()
            .map(|(page, letter)| {
                format!("https://animeav1.com/catalogo?letter={letter}&page={page}")
            })
            .collect::<Vec<_>>();

        let total = urls.len();

        let bodies = stream::iter(urls)
            .map(|url| {
                let client = client.clone();
                let completed = progress.clone();
                tokio::spawn(async move {
                    let mut retries = (1..=100).rev();
                    let body = loop {
                        if let Ok(Ok(response)) =
                            timeout(Duration::from_millis(1500), client.get(&url).send()).await
                            && let Ok(body) = response.text().await
                        {
                            break body;
                        }

                        #[allow(clippy::expect_used)]
                        retries.next().unwrap_or_else(|| {
                            error!("Max retries reached for {url}");
                            exit(1);
                        });
                    };
                    completed.fetch_add(1, Ordering::Relaxed);
                    body
                })
            })
            .buffer_unordered(total)
            .filter_map(async |result| result.ok())
            .collect::<String>()
            .await;

        #[allow(clippy::expect_used)]
        let anime_list_re = Regex::new(r"results:\s*\[(.*?)\],").expect("Regex failed to compile");
        let anime_list_section = anime_list_re
            .captures_iter(&bodies)
            .par_bridge()
            .filter_map(|c| Some(c.get(0)?.as_str()))
            .collect::<String>()
            .replace('\\', "");

        #[allow(clippy::expect_used)]
        let anime_re =
            Regex::new(r#"\{id:"(.*?)",title:"(.*?)",synopsis:"(.*?)",categoryId.*?slug:"(.*?)",category.*?\}"#)
                .expect("Regex failed to compile");

        let mut animes = anime_re
            .captures_iter(&anime_list_section)
            .par_bridge()
            .filter_map(|c| {
                let id = c.get(1)?.as_str();
                let title = c.get(2)?.as_str().to_owned();
                let synopsis = c
                    .get(3)?
                    .as_str()
                    .replace(r"\n", "\n")
                    .replace(r".nn", ". ");
                let slug = c.get(4)?.as_str().to_owned();
                Some(Anime {
                    title,
                    slug,
                    synopsis,
                    image_url: format!("https://cdn.animeav1.com/covers/{id}.jpg"),
                })
            })
            .collect::<Vec<_>>();

        animes.par_sort();

        Ok(animes)
    }

    async fn try_get_episodes(client: &Client, slug: &str) -> Result<Vec<f64>, Box<dyn Error>> {
        let mut retries = (1..=100).rev();
        let url = format!("https://animeav1.com/media/{slug}");
        let anime = loop {
            if let Ok(Ok(response)) =
                timeout(Duration::from_millis(1500), client.get(&url).send()).await
                && let Ok(body) = response.text().await
            {
                break body;
            }

            #[allow(clippy::expect_used)]
            retries.next().unwrap_or_else(|| {
                error!("Max retries reached for {url}");
                exit(1);
            });
        };

        let episodes_re = Regex::new(r"number:(.*?)}")?;
        let mut episodes = episodes_re
            .captures_iter(&anime)
            .par_bridge()
            .filter_map(|c| c.get(1))
            .filter_map(|m| m.as_str().parse::<f64>().ok())
            .collect::<Vec<_>>();

        episodes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Less));

        Ok(episodes)
    }

    async fn try_get_mirrors(client: &Client, slug: &str, episode: f64) -> Vec<String> {
        let mut retries = (1..=100).rev();
        let url = format!("https://animeav1.com/media/{slug}/{episode}");
        let response = loop {
            if let Ok(Ok(response)) =
                timeout(Duration::from_millis(1500), client.get(&url).send()).await
                && let Ok(body) = response.text().await
            {
                break body;
            }

            #[allow(clippy::expect_used)]
            retries.next().unwrap_or_else(|| {
                error!("Max retries reached for {url}");
                exit(1);
            });
        };

        #[allow(clippy::expect_used)]
        let embeds_re =
            Regex::new(r"embeds:\s*\{([^}]*\{[^}]*\})*[^}]*\}").expect("Regex failed to compile");
        let embeds_section = embeds_re
            .captures(&response)
            .and_then(|c| c.get(0))
            .map_or_default(|matches| matches.as_str());

        #[allow(clippy::expect_used)]
        let sub_re =
            Regex::new(r"SUB:\s*\[([^]]*\{[^]]*\})*[^]]*\]").expect("Regex failed to compile");
        let sub_section = sub_re
            .captures(embeds_section)
            .and_then(|c| c.get(0))
            .map_or_default(|matches| matches.as_str());

        #[allow(clippy::expect_used)]
        let url_re = Regex::new(r#"url:\s*"([^"]+)"#).expect("Regex failed to compile");
        let mirrors: Vec<String> = url_re
            .captures_iter(sub_section)
            .par_bridge()
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .collect();

        mirrors
    }

    fn pages() -> usize {
        (1..=PAGES).cartesian_product(LETTERS.chars()).count()
    }
}
