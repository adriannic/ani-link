use iced::{
    Border, Element, Event, Font, Length, Padding, Subscription, Task,
    alignment::{Horizontal, Vertical},
    event::{self, Status},
    keyboard::{
        Event::KeyPressed,
        Key,
        key::Named::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape},
    },
    never,
    widget::{
        Column, Id, Scrollable, column, container,
        image::{Handle, Image},
        operation::{focus, focus_next, snap_to},
        rich_text, row,
        scrollable::{self, Direction, Scrollbar},
        span, text, text_input,
    },
};
use itertools::Itertools;
use notify_rust::Notification;
use rayon::prelude::*;
use reqwest::Client;
use rust_fuzzy_search::fuzzy_compare;
use rust_i18n::t;
use std::{
    env::temp_dir,
    fs::{create_dir_all, write},
    mem,
    process::{Command, Stdio},
    sync::{Arc, atomic::AtomicUsize},
};
use tokio::runtime::Handle as TokioHandle;

use crate::{
    app,
    config::Config,
    download::DownloadToken,
    episodes_page::{EpisodesPage, WHITELIST},
    list_query_state::ListQueryState,
    main_menu_page::{MainMenuPage, Selection},
    page::{AppUpdate, Page},
    presets::{highlight, square_box, transparent_button_cond},
    scraper::anime::Anime,
};

pub const SEARCH_BAR_ID: &str = "search_bar";
pub const SEARCH_SCROLLABLE_ID: &str = "search_scrollable";

#[derive(Debug, Clone)]
pub enum Message {
    UpdateSearch(String),
    UpdateImage(Option<Handle>),
    Click(usize),
    Submit,
    KeyPressed(Key),
    Retrieved(Anime, Vec<f64>),
}

pub struct SearchPage {
    pub config: Config,
    pub client: Client,
    pub anime_list: Vec<Anime>,
    pub query: String,
    pub selected: usize,
    pub filtered_list: Vec<Anime>,
    pub image: Option<Handle>,
}

impl Page for SearchPage {
    #[allow(clippy::too_many_lines)]
    fn view(&self) -> iced::Element<'_, crate::app::Message> {
        let selected = self.selected;
        let anime = self
            .filtered_list
            .get(self.selected)
            .map_or_default(ToOwned::to_owned);
        column![
            square_box(
                column![
                    text_input(&format!("{}...", t!("anime")), &self.query)
                        .id(Id::new(SEARCH_BAR_ID))
                        .style(move |theme: &iced::Theme, _| text_input::Style {
                            background: iced::Background::Color(theme.palette().background),
                            border: Border::default().width(0),
                            icon: theme.palette().primary,
                            placeholder: highlight(theme.palette().text, 20.0),
                            value: theme.palette().text,
                            selection: theme.palette().primary,
                        })
                        .on_input(|s| app::Message::Search(Message::UpdateSearch(s)))
                        .on_submit(app::Message::Search(Message::Submit))
                ]
                .spacing(3)
                .padding(3)
            )
            .height(Length::Fixed(39.0)),
            row![
                square_box(
                    column![
                        container(
                            Scrollable::new(Column::with_children(
                                self.filtered_list.iter().enumerate().map(|(i, anime)| {
                                    let name = &anime.title;
                                    Element::new(
                                        transparent_button_cond(name, || selected == i)
                                            .on_press(app::Message::Search(Message::Click(i))),
                                    )
                                })
                            ))
                            .id(Id::new(SEARCH_SCROLLABLE_ID))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .direction(Direction::Vertical(Scrollbar::new()))
                        )
                        .padding(Padding {
                            top: 6.0,
                            right: 6.0,
                            bottom: 3.0,
                            left: 6.0
                        }),
                        container(
                            rich_text![
                                span(format!("{}:", t!("up")))
                                    .color(self.config.theme().palette().text),
                                span(" ↑ K ").color(self.config.theme().palette().primary),
                                span(format!(" {}:", t!("down")))
                                    .color(self.config.theme().palette().text),
                                span(" ↓ J ").color(self.config.theme().palette().primary),
                                span(format!(" {}:", t!("confirm")))
                                    .color(self.config.theme().palette().text),
                                span(" → L Enter ").color(self.config.theme().palette().primary),
                                span(format!(" {}:", t!("search")))
                                    .color(self.config.theme().palette().text),
                                span(" F / ").color(self.config.theme().palette().primary),
                                span(format!(" {}:", t!("download")))
                                    .color(self.config.theme().palette().text),
                                span(" D ").color(self.config.theme().palette().primary),
                                span(" Syncplay:").color(self.config.theme().palette().text),
                                span(" S ").color(self.config.theme().palette().primary),
                                span(format!(" {}:", t!("exit")))
                                    .color(self.config.theme().palette().text),
                                span(" ← H Esc Q").color(self.config.theme().palette().primary),
                            ]
                            .on_link_click(never)
                        )
                        .align_x(Horizontal::Center)
                        .width(Length::Fill)
                        .clip(true),
                    ]
                    .spacing(3)
                    .padding(3)
                )
                .width(Length::FillPortion(2)),
                square_box(container(
                    column![
                        Scrollable::new(self.image.as_ref().map_or_else(
                            || column![].spacing(6).padding(6),
                            |handle| {
                                column![
                                    column![
                                        Image::new(handle).width(Length::Fill),
                                        text(anime.title)
                                            .font(Font {
                                                weight: iced::font::Weight::Bold,
                                                ..Font::DEFAULT
                                            })
                                            .style(|theme: &iced::Theme| text::Style {
                                                color: Some(theme.palette().primary)
                                            })
                                            .width(Length::Fill)
                                            .align_x(Horizontal::Center)
                                            .align_y(Vertical::Bottom)
                                    ],
                                    text(anime.synopsis).width(Length::Fill)
                                ]
                                .spacing(6)
                                .padding(6)
                            }
                        ))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .direction(Direction::Vertical(Scrollbar::new()))
                    ]
                    .spacing(6)
                    .padding(6)
                ))
                .width(Length::FillPortion(1))
            ]
        ]
        .into()
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: crate::app::Message) -> AppUpdate {
        if let app::Message::Search(message) = message {
            match message {
                Message::Retrieved(anime, episodes) => AppUpdate::Page(Box::new(EpisodesPage {
                    config: mem::take(&mut self.config),
                    client: mem::take(&mut self.client),
                    search_query: mem::take(&mut self.query),
                    search_selected: self.selected,
                    selected: 0,
                    anime_list: mem::take(&mut self.anime_list),
                    anime,
                    episodes,
                })),
                Message::UpdateSearch(text) => {
                    self.query = text;
                    let image_task = self.fuzzy();
                    AppUpdate::Task(Task::batch(vec![self.scroll_to_index(), image_task]))
                }
                Message::UpdateImage(handle) => {
                    self.image = handle;
                    AppUpdate::None
                }
                Message::Submit => AppUpdate::Task(focus_next()),
                Message::Click(index) => {
                    if self.selected != index {
                        self.selected = index;
                        self.image = None;
                        if let Some(image_url) = self
                            .filtered_list
                            .get(index)
                            .map(|anime| anime.image_url.clone())
                        {
                            return AppUpdate::Task(Task::batch(vec![
                                Task::perform(
                                    retrieve_image(self.client.clone(), image_url),
                                    |handle| app::Message::Search(Message::UpdateImage(handle)),
                                ),
                                self.scroll_to_index(),
                            ]));
                        }
                        return AppUpdate::None;
                    }

                    if let Some(anime) = self.filtered_list.get(self.selected) {
                        let anime = anime.clone();
                        let scraper = self.config.scraper;
                        let client = self.client.clone();

                        return AppUpdate::Task(Task::perform(
                            async move {
                                let episodes = scraper
                                    .try_get_episodes(&client, &anime.slug)
                                    .await
                                    .unwrap_or_default();

                                (anime.clone(), episodes)
                            },
                            |(anime, episodes)| {
                                app::Message::Search(Message::Retrieved(anime, episodes))
                            },
                        ));
                    }
                    AppUpdate::None
                }
                Message::KeyPressed(key) => match key.as_ref() {
                    Key::Character("j") | Key::Named(ArrowDown) => {
                        let old = self.selected;
                        self.selected = self
                            .selected
                            .saturating_add(1)
                            .clamp(0, self.filtered_list.len());

                        if self.selected != old {
                            self.image = None;
                            if let Some(image_url) = self
                                .filtered_list
                                .get(self.selected)
                                .map(|anime| anime.image_url.clone())
                            {
                                return AppUpdate::Task(Task::batch(vec![
                                    Task::perform(
                                        retrieve_image(self.client.clone(), image_url),
                                        |handle| app::Message::Search(Message::UpdateImage(handle)),
                                    ),
                                    self.scroll_to_index(),
                                ]));
                            }
                        }
                        AppUpdate::None
                    }
                    Key::Character("k") | Key::Named(ArrowUp) => {
                        if self.selected > 0 {
                            self.selected = self.selected.saturating_sub(1);
                            self.image = None;
                            if let Some(image_url) = self
                                .filtered_list
                                .get(self.selected)
                                .map(|anime| anime.image_url.clone())
                            {
                                return AppUpdate::Task(Task::batch(vec![
                                    Task::perform(
                                        retrieve_image(self.client.clone(), image_url),
                                        |handle| app::Message::Search(Message::UpdateImage(handle)),
                                    ),
                                    self.scroll_to_index(),
                                ]));
                            }
                        }
                        AppUpdate::None
                    }
                    Key::Character("l") | Key::Named(ArrowRight | Enter) => {
                        if let Some(anime) = self.filtered_list.get(self.selected) {
                            let anime = anime.clone();

                            let scraper = self.config.scraper;
                            let client = self.client.clone();

                            return AppUpdate::Task(Task::perform(
                                async move {
                                    let episodes = scraper
                                        .try_get_episodes(&client, &anime.slug)
                                        .await
                                        .unwrap_or_default();

                                    (anime.clone(), episodes)
                                },
                                |(anime, episodes)| {
                                    app::Message::Search(Message::Retrieved(anime, episodes))
                                },
                            ));
                        }
                        AppUpdate::None
                    }
                    Key::Character("f" | "/") => {
                        self.selected = 0;
                        AppUpdate::Task(Task::batch([
                            focus(Id::new(SEARCH_BAR_ID)),
                            self.scroll_to_index(),
                        ]))
                    }
                    Key::Character("d") => {
                        if let Some(anime) = self.filtered_list.get(self.selected) {
                            let anime = anime.clone();
                            let episodes = TokioHandle::current()
                                .block_on(
                                    self.config
                                        .scraper
                                        .try_get_episodes(&self.client, &anime.slug),
                                )
                                .unwrap_or_default();

                            let _ = Notification::new()
                                .summary("Ani-link")
                                .body(&t!(
                                    "downloading-anime",
                                    count = episodes.len(),
                                    name = anime.title
                                ))
                                .show()
                                .is_ok();

                            return AppUpdate::Task(Task::perform(
                                async move {
                                    episodes
                                        .into_iter()
                                        .map(|episode| DownloadToken {
                                            name: anime.title.clone(),
                                            slug: anime.slug.clone(),
                                            episode,
                                        })
                                        .collect_vec()
                                },
                                app::Message::Download,
                            ));
                        }
                        AppUpdate::None
                    }
                    Key::Character("s") => {
                        if let Some(anime) = &self.filtered_list.get(self.selected) {
                            self.stream_anime(anime);
                        }
                        AppUpdate::None
                    }
                    Key::Character("q" | "h") | Key::Named(Escape | ArrowLeft) => {
                        AppUpdate::Page(Box::new(MainMenuPage {
                            config: mem::take(&mut self.config),
                            client: mem::take(&mut self.client),
                            selection: Selection::Anime,
                            anime_list: ListQueryState::Obtained(
                                mem::take(&mut self.anime_list),
                                Arc::new(AtomicUsize::new(self.config.scraper.pages())),
                            ),
                            waiting: false,
                        }))
                    }
                    _ => AppUpdate::None,
                },
            }
        } else {
            AppUpdate::None
        }
    }

    fn subscription(&self) -> iced::Subscription<crate::app::Message> {
        Subscription::batch(vec![event::listen_with(move |event, status, _| {
            match (event, status) {
                (Event::Keyboard(KeyPressed { key, .. }), Status::Ignored) => {
                    Some(app::Message::Search(Message::KeyPressed(key)))
                }
                _ => None,
            }
        })])
    }

    fn theme(&self) -> iced::Theme {
        self.config.theme()
    }
}

impl SearchPage {
    fn scroll_to_index(&self) -> Task<app::Message> {
        let list_len = self.filtered_list.len();

        if self.selected >= list_len {
            return Task::none();
        }

        #[allow(clippy::cast_precision_loss)]
        #[allow(clippy::as_conversions)]
        let offset = self.selected as f32 / list_len as f32;

        snap_to(
            Id::new(SEARCH_SCROLLABLE_ID),
            scrollable::RelativeOffset {
                x: 0.0,
                y: offset.clamp(0.0, 1.0),
            },
        )
    }

    pub fn fuzzy(&mut self) -> Task<app::Message> {
        let mut result = self
            .anime_list
            .as_slice()
            .into_par_iter()
            .filter_map(|anime| {
                vec![anime.title.as_str(), &anime.slug.as_str()]
                    .into_par_iter()
                    .map(|name| {
                        let name = name.to_lowercase();
                        let score = fuzzy_compare(&self.query, &name);
                        (name, score)
                    })
                    .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Less))
                    .map(|(_, score)| (anime.clone(), score))
            })
            .collect::<Vec<_>>();

        result.par_sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Less));

        self.filtered_list = result.into_iter().map(|(anime, _)| anime).collect();
        self.image = None;
        if let Some(image_url) = self
            .filtered_list
            .get(self.selected)
            .map(|anime| anime.image_url.clone())
        {
            return Task::perform(retrieve_image(self.client.clone(), image_url), |handle| {
                app::Message::Search(Message::UpdateImage(handle))
            });
        }
        Task::none()
    }

    fn stream_anime(&self, anime: &Anime) {
        let viewable = TokioHandle::current()
            .block_on(
                self.config
                    .scraper
                    .try_get_episodes(&self.client, &anime.slug),
            )
            .unwrap_or_default()
            .iter()
            .flat_map(|&episode| {
                TokioHandle::current()
                    .block_on(self.config.scraper.try_get_mirrors(
                        &self.client,
                        &anime.slug,
                        episode,
                    ))
                    .iter()
                    .filter(|mirror| WHITELIST.iter().any(|elem| mirror.contains(elem)))
                    .map(ToOwned::to_owned)
                    .collect_vec()
            })
            .join("\n");

        let path = temp_dir().join("ani-link");
        #[allow(clippy::expect_used)]
        create_dir_all(&path).expect("couldn't create tmp dir");

        #[allow(clippy::expect_used)]
        write(path.join("playlist.txt"), viewable).expect("Couldn't create playlist file");

        let mut command = Command::new(format!(
            "syncplay{}",
            if cfg!(target_os = "windows") {
                ".exe"
            } else {
                ""
            }
        ));

        #[allow(clippy::expect_used)]
        let success = command
            .arg("--load-playlist-from-file")
            .arg(path.to_str().expect("Couldn't convert path to string"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();

        if !success {
            let _ = Notification::new()
                .summary("Ani-link")
                .body(&t!("error-syncplay"))
                .show()
                .is_ok();
        }
    }
}

pub async fn retrieve_image(client: Client, image_url: String) -> Option<Handle> {
    Some(Handle::from_bytes(
        tokio::spawn(async move { client.get(image_url).send().await.ok()?.bytes().await.ok() })
            .await
            .ok()??,
    ))
}
