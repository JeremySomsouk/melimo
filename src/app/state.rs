use super::action::{Action, StreamInfo};
use crate::provider::{BrowseKind, BrowseResults, Playlist, ProviderId, Track};
use rand::seq::SliceRandom;
use std::collections::VecDeque;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    Queue,
    Track,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Queue,
            Self::Queue => Self::Track,
            Self::Track => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Queue => "Queue",
            Self::Track => "Track",
        }
    }
}

#[derive(Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Search,
    NowPlaying,
    Discover,
    Queue,
}

#[derive(Default, PartialEq, Eq, Clone)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
    Finished,
    Error(String),
}

/// Output gain with a mute toggle that remembers the previous level.
#[derive(Clone, Copy)]
pub struct Volume {
    level: f32,
    muted: bool,
    before_mute: f32,
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            level: 1.0,
            muted: false,
            before_mute: 1.0,
        }
    }
}

impl Volume {
    const STEP: f32 = 0.05;

    pub fn from_percent(percent: u8) -> Self {
        let level = (f32::from(percent.min(100)) / 100.0).clamp(0.0, 1.0);
        Self {
            level,
            muted: false,
            before_mute: level,
        }
    }

    /// Gain actually sent to the audio device (0.0 while muted).
    pub fn effective(&self) -> f32 {
        if self.muted { 0.0 } else { self.level }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn percent(&self) -> u8 {
        (self.effective() * 100.0).round() as u8
    }

    pub fn up(&mut self) {
        let base = self.unmuted_level();
        self.level = (base + Self::STEP).min(1.0);
        self.muted = false;
    }

    pub fn down(&mut self) {
        let base = self.unmuted_level();
        self.level = (base - Self::STEP).max(0.0);
        self.muted = false;
    }

    pub fn toggle_mute(&mut self) {
        if self.muted {
            self.muted = false;
        } else {
            self.before_mute = self.level;
            self.muted = true;
        }
    }

    fn unmuted_level(&self) -> f32 {
        if self.muted {
            self.before_mute
        } else {
            self.level
        }
    }
}

#[derive(Default)]
pub struct App {
    pub search_provider: ProviderId,
    pub search_all: bool,
    pub providers: Vec<ProviderId>,
    pub repeat: RepeatMode,
    pub karaoke: bool,
    pub lyrics: Option<Result<crate::provider::Lyrics, String>>,
    pub quit: bool,
    pub show_help: bool,
    pub editing: bool,
    pub query: String,
    pub filter_editing: bool,
    pub list_filter: String,
    pub tracks: Vec<Track>,
    pub selected: Option<usize>,
    pub opened: Option<Track>,
    pub view: View,
    pub loading: bool,
    pub error: Option<String>,
    pub searched: bool,
    pub search_page: usize,
    pub can_load_more: bool,
    last_search_query: String,
    pub playlists: Vec<Playlist>,
    pub playlist_search: bool,
    pub showing_playlists: bool,
    pub collection: Option<String>,
    pub queue: VecDeque<Track>,
    history: VecDeque<Track>,
    // A late disk read must not refill a lineup the listener has cleared or replaced.
    pub(super) queue_generation: u64,
    pub notice: Option<String>,
    pending_playlist_play: Option<bool>,
    request_id: u64,
    pub playback_id: u64,
    pub playback: PlaybackState,
    pub elapsed: u64,
    pub elapsed_ms: u64,
    pub buffering: bool,
    pub pause_requested: bool,
    pub volume: Volume,
    pub stream_info: Option<StreamInfo>,
    pub next_prepared: bool,
    pub seek_step_secs: u64,
    pub theme_name: String,
    pub mouse_enabled: bool,
}

pub struct SearchRequest {
    pub provider: ProviderId,
    pub search_all: bool,
    pub id: u64,
    pub query: String,
    pub kind: BrowseKind,
    pub page: usize,
}

pub const DISCOVER: &[(&str, &str)] = &[
    ("For you · Deezer Flow", ""),
    ("Familiar · your favorites", ""),
    ("Discover · Flow excluding favorites", ""),
    ("Your playlists", ""),
    ("Genre · Hip-hop / rap", "hip hop"),
    ("Genre · Rock", "rock"),
    ("Genre · Pop", "pop"),
    ("Genre · Jazz", "jazz"),
    ("Genre · Electronic", "electronic"),
    ("Genre · Classical", "classical"),
    ("Focus / study", "focus"),
    ("Relax / chill", "chill"),
    ("Workout / running", "workout"),
    ("Party", "party"),
    ("Sleep", "sleep"),
    ("Happy", "happy"),
    ("Sad", "sad"),
    ("Search playlists by keyword…", ""),
];

pub const DISCOVER_GROUPS: &[(&str, &[usize])] = &[
    ("Your music", &[0, 1, 2, 3, 17]),
    ("Genres", &[4, 5, 6, 7, 8, 9]),
    ("Mood / Activity", &[10, 11, 12, 13, 14, 15, 16]),
];

impl App {
    const HISTORY_LIMIT: usize = 64;

    pub fn seek_step(&self) -> u64 {
        if self.seek_step_secs == 0 {
            10
        } else {
            self.seek_step_secs
        }
    }

    pub fn search_label(&self) -> &str {
        if self.search_all {
            "All (Deezer + Invidious)"
        } else {
            self.search_provider.name()
        }
    }

    pub fn has_previous(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn filtered_track_indices(&self) -> Vec<usize> {
        let needle = self.list_filter.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return (0..self.tracks.len()).collect();
        }
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.title.to_ascii_lowercase().contains(&needle)
                    || t.artist.to_ascii_lowercase().contains(&needle)
                    || t.album.to_ascii_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn filtered_playlist_indices(&self) -> Vec<usize> {
        let needle = self.list_filter.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return (0..self.playlists.len()).collect();
        }
        self.playlists
            .iter()
            .enumerate()
            .filter(|(_, p)| p.title.to_ascii_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn filtered_queue_indices(&self) -> Vec<usize> {
        let needle = self.list_filter.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return (0..self.queue.len()).collect();
        }
        self.queue
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.title.to_ascii_lowercase().contains(&needle)
                    || t.artist.to_ascii_lowercase().contains(&needle)
                    || t.album.to_ascii_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn selected_track_index(&self) -> Option<usize> {
        let row = self.selected?;
        self.filtered_track_indices().get(row).copied()
    }

    pub fn selected_playlist_index(&self) -> Option<usize> {
        let row = self.selected?;
        self.filtered_playlist_indices().get(row).copied()
    }

    pub fn selected_queue_index(&self) -> Option<usize> {
        let row = self.selected?;
        self.filtered_queue_indices().get(row).copied()
    }

    pub fn selected_track(&self) -> Option<&Track> {
        match self.view {
            View::Search if !self.showing_playlists => {
                self.selected_track_index().and_then(|i| self.tracks.get(i))
            }
            View::Queue => self.selected_queue_index().and_then(|i| self.queue.get(i)),
            View::NowPlaying => self.opened.as_ref(),
            _ => None,
        }
    }

    fn clear_filter(&mut self) {
        self.filter_editing = false;
        self.list_filter.clear();
    }

    fn begin_playback(&mut self, track: Track) {
        if let Some(previous) = self.opened.take()
            && (previous.provider != track.provider || previous.id != track.id)
        {
            if self.history.len() == Self::HISTORY_LIMIT {
                self.history.pop_front();
            }
            self.history.push_back(previous);
        }
        self.notice = None;
        self.lyrics = None;
        self.stream_info = None;
        self.opened = Some(track);
        self.playback_id += 1;
        self.playback = PlaybackState::Loading;
        self.elapsed = 0;
        self.elapsed_ms = 0;
        self.pause_requested = false;
        self.buffering = false;
    }

    fn replay_current(&mut self) {
        self.stream_info = None;
        self.playback_id += 1;
        self.playback = PlaybackState::Loading;
        self.elapsed = 0;
        self.elapsed_ms = 0;
        self.pause_requested = false;
        self.buffering = false;
    }

    fn advance_queue(&mut self) -> bool {
        let Some(track) = self.queue.pop_front() else {
            return false;
        };
        if self.view == View::Queue {
            let count = self.filtered_queue_indices().len();
            self.selected = count
                .checked_sub(1)
                .map(|last| self.selected.unwrap_or(0).saturating_sub(1).min(last));
        }
        self.begin_playback(track);
        true
    }

    fn browse(&mut self, kind: BrowseKind, query: String) -> Option<SearchRequest> {
        self.request_id += 1;
        self.pending_playlist_play = None;
        self.loading = true;
        self.error = None;
        self.editing = false;
        self.clear_filter();
        self.view = View::Search;
        self.showing_playlists = matches!(kind, BrowseKind::Playlists | BrowseKind::Library);
        self.tracks.clear();
        self.playlists.clear();
        self.selected = None;
        self.search_page = 0;
        self.can_load_more = false;
        self.last_search_query = if matches!(kind, BrowseKind::Tracks) {
            query.clone()
        } else {
            String::new()
        };
        Some(SearchRequest {
            provider: self.search_provider,
            search_all: self.search_all && matches!(kind, BrowseKind::Tracks),
            id: self.request_id,
            query,
            kind,
            page: 0,
        })
    }
    fn result_count(&self) -> usize {
        if self.view == View::Queue {
            self.filtered_queue_indices().len()
        } else if self.view == View::Discover {
            DISCOVER.len()
        } else if self.showing_playlists {
            self.filtered_playlist_indices().len()
        } else {
            self.filtered_track_indices().len()
        }
    }

    pub fn update(&mut self, action: Action) -> Option<SearchRequest> {
        match action {
            Action::CycleProvider => {
                if self.providers.len() > 1 {
                    if self.search_all {
                        self.search_all = false;
                        self.search_provider = self.providers[0];
                    } else if let Some(index) = self
                        .providers
                        .iter()
                        .position(|p| *p == self.search_provider)
                    {
                        if index + 1 < self.providers.len() {
                            self.search_provider = self.providers[index + 1];
                        } else {
                            self.search_all = true;
                        }
                    }
                }
                self.request_id += 1;
                self.pending_playlist_play = None;
                self.loading = false;
                self.playlist_search = false;
                self.showing_playlists = false;
                self.clear_filter();
                self.tracks.clear();
                self.playlists.clear();
                self.selected = None;
                self.collection = None;
                self.error = None;
                self.searched = false;
                self.search_page = 0;
                self.can_load_more = false;
                self.view = View::Search;
                self.notice = Some(format!("{} search · / to edit", self.search_label()));
            }
            Action::CycleRepeat => {
                self.repeat = self.repeat.next();
                self.notice = Some(format!("Repeat: {}", self.repeat.label()));
            }
            Action::ClearQueue => {
                if self.queue.is_empty() {
                    self.notice = Some("Queue is already empty.".into());
                } else {
                    self.queue_generation = self.queue_generation.wrapping_add(1);
                    self.queue.clear();
                    self.clear_filter();
                    if self.view == View::Queue {
                        self.selected = None;
                    }
                    self.notice = Some("Queue cleared.".into());
                }
            }
            Action::ShuffleQueue => {
                if self.queue.len() < 2 {
                    self.notice = Some("Add at least two upcoming tracks to shuffle.".into());
                } else {
                    let mut items: Vec<Track> = self.queue.drain(..).collect();
                    items.shuffle(&mut rand::rng());
                    self.queue = items.into();
                    if self.view == View::Queue {
                        self.selected = (self.result_count() > 0).then_some(0);
                    }
                    self.notice = Some("Shuffled upcoming queue.".into());
                }
            }
            Action::ToggleLyrics => {
                self.karaoke = !self.karaoke;
                if self.opened.is_some() {
                    self.view = View::NowPlaying;
                    self.pending_playlist_play = None;
                }
            }
            Action::LyricsFinished { id, result } => {
                if id == self.playback_id {
                    self.lyrics = Some(result);
                }
            }
            Action::Login
            | Action::ToggleFavorite
            | Action::SaveQueue(_)
            | Action::RestoreQueue(_)
            | Action::Redraw => {}
            Action::QueueSaved { name, result } => super::saved::on_saved(self, name, result),
            Action::QueueLoaded {
                generation,
                name,
                result,
            } => {
                if generation == self.queue_generation {
                    super::saved::on_loaded(self, name, result);
                }
            }
            Action::QueueNext if self.view == View::Queue => {
                if let Some(index) = self.selected_queue_index()
                    && let Some(track) = self.queue.remove(index)
                {
                    self.queue.push_front(track);
                    if self.list_filter.is_empty() {
                        self.selected = Some(0);
                    } else {
                        self.selected = (self.result_count() > 0).then_some(0);
                    }
                    self.notice = Some("Selected track is next.".into());
                }
            }
            Action::Enqueue | Action::QueueNext => {
                if self.view == View::Search
                    && !self.showing_playlists
                    && let Some(track) = self.selected_track().cloned()
                {
                    if matches!(action, Action::QueueNext) {
                        self.queue.push_front(track);
                        self.notice = Some("Queued to play next.".into());
                    } else {
                        self.queue.push_back(track);
                        self.notice = Some("Added to the queue. Press b to view it.".into());
                    }
                }
            }
            Action::MoveQueued(direction) => {
                if self.view == View::Queue
                    && self.list_filter.is_empty()
                    && let Some(index) = self.selected
                    && index < self.queue.len()
                {
                    let target = index
                        .saturating_add_signed(direction.signum())
                        .min(self.queue.len() - 1);
                    self.queue.swap(index, target);
                    self.selected = Some(target);
                }
            }
            Action::RemoveQueued => {
                if self.view == View::Queue
                    && let Some(index) = self.selected_queue_index()
                {
                    let row = self.selected.unwrap_or(0);
                    self.queue.remove(index);
                    self.selected = self.result_count().checked_sub(1).map(|last| row.min(last));
                }
            }
            Action::FavoriteFinished(result) => {
                self.notice = Some(match result {
                    Ok(true) => "Added to Deezer favorites.".into(),
                    Ok(false) => "Removed from Deezer favorites.".into(),
                    Err(error) => error,
                })
            }
            Action::ShowPlayer => {
                if self.opened.is_some() {
                    self.view = View::NowPlaying;
                    self.editing = false;
                    self.clear_filter();
                    self.pending_playlist_play = None;
                } else {
                    self.notice = Some("Choose a track or playlist first.".into());
                }
            }
            Action::ShowQueue => {
                self.pending_playlist_play = None;
                self.view = View::Queue;
                self.editing = false;
                self.clear_filter();
                self.selected = (!self.queue.is_empty()).then_some(0);
            }
            Action::PlayAll | Action::ShufflePlay
                if self.showing_playlists && self.view == View::Search =>
            {
                if let Some(playlist) = self
                    .selected_playlist_index()
                    .and_then(|i| self.playlists.get(i))
                    .cloned()
                {
                    let shuffle = matches!(action, Action::ShufflePlay);
                    self.collection = Some(format!("{} · first 1,000 tracks", playlist.title));
                    let request = self.browse(BrowseKind::Playlist(playlist.id), String::new());
                    self.pending_playlist_play = Some(shuffle);
                    return request;
                }
            }
            Action::ShufflePlay => {
                let mut tracks: Vec<Track> = if self.view == View::Search && !self.showing_playlists
                {
                    self.filtered_track_indices()
                        .into_iter()
                        .map(|i| self.tracks[i].clone())
                        .collect()
                } else {
                    self.queue.iter().cloned().collect()
                };
                if !tracks.is_empty() {
                    tracks.shuffle(&mut rand::rng());
                    self.queue_generation = self.queue_generation.wrapping_add(1);
                    self.queue = tracks.into();
                    if let Some(track) = self.queue.pop_front() {
                        self.begin_playback(track);
                        self.view = View::NowPlaying;
                    }
                }
            }
            Action::Discover => {
                self.request_id += 1; // Ignore an outstanding search when changing views.
                self.loading = false;
                self.view = View::Discover;
                self.pending_playlist_play = None;
                self.editing = false;
                self.clear_filter();
                self.selected = Some(0);
                if self.search_provider == ProviderId::Invidious && !self.search_all {
                    self.view = View::Search;
                    self.selected = (!self.tracks.is_empty()).then_some(0);
                    self.notice =
                        Some("Invidious: / to search videos · P switches provider.".into());
                }
            }
            Action::ToggleSearchKind => {
                if self.search_all || self.search_provider == ProviderId::Invidious {
                    self.notice = Some(
                        "Playlist search is only available when Deezer is selected. Press P to switch."
                            .into(),
                    );
                    return None;
                }
                self.playlist_search = !self.playlist_search;
                self.showing_playlists = self.playlist_search;
                self.request_id += 1;
                self.loading = false;
                self.clear_filter();
                self.tracks.clear();
                self.playlists.clear();
                self.selected = None;
                self.collection = None;
                self.error = None;
                self.searched = false;
                self.search_page = 0;
                self.can_load_more = false;
                self.view = View::Search;
            }
            Action::PlayAll if !self.tracks.is_empty() && !self.showing_playlists => {
                let items: Vec<Track> = self
                    .filtered_track_indices()
                    .into_iter()
                    .map(|i| self.tracks[i].clone())
                    .collect();
                if let Some((first, rest)) = items.split_first() {
                    self.queue_generation = self.queue_generation.wrapping_add(1);
                    self.queue = rest.iter().cloned().collect();
                    self.begin_playback(first.clone());
                    self.view = View::NowPlaying;
                }
            }
            Action::PlayAll => {}
            Action::NextTrack => {
                self.pending_playlist_play = None;
                if self.repeat == RepeatMode::Queue
                    && let Some(current) = self.opened.clone()
                {
                    self.queue.push_back(current);
                }
                if !self.advance_queue() {
                    self.update(Action::StopPlayback);
                }
            }
            Action::PreviousTrack => {
                if let Some(previous) = self.history.pop_back() {
                    self.pending_playlist_play = None;
                    if let Some(current) = self.opened.take() {
                        self.queue.push_front(current);
                        if self.view == View::Queue {
                            self.selected = Some(self.selected.map_or(0, |i| i + 1));
                        }
                    }
                    self.begin_playback(previous);
                } else {
                    self.notice = Some("No previous track in this session.".into());
                }
            }
            Action::BrowseFinished { id, result } if id == self.request_id => {
                self.loading = false;
                self.searched = true;
                match result {
                    Ok(BrowseResults::Tracks(tracks)) => {
                        self.tracks = tracks;
                        self.showing_playlists = false;
                    }
                    Ok(BrowseResults::Playlists(lists)) => {
                        self.playlists = lists;
                        self.showing_playlists = true;
                    }
                    Err(error) => self.error = Some(error),
                }
                if self.view == View::Search {
                    self.selected = (self.result_count() > 0).then_some(0);
                }
                if let Some(shuffle) = self.pending_playlist_play.take()
                    && self.error.is_none()
                    && !self.tracks.is_empty()
                {
                    self.update(if shuffle {
                        Action::ShufflePlay
                    } else {
                        Action::PlayAll
                    });
                }
            }
            Action::BrowseFinished { .. } => {}
            Action::TogglePause => {
                if matches!(
                    self.playback,
                    PlaybackState::Loading | PlaybackState::Playing | PlaybackState::Paused
                ) {
                    self.pause_requested = !self.pause_requested;
                }
            }
            Action::VolumeUp => self.volume.up(),
            Action::VolumeDown => self.volume.down(),
            Action::ToggleMute => self.volume.toggle_mute(),
            Action::SeekRelative(delta) => {
                if let Some(track) = &self.opened
                    && !matches!(
                        self.playback,
                        PlaybackState::Stopped | PlaybackState::Error(_)
                    )
                {
                    self.elapsed = self
                        .elapsed
                        .saturating_add_signed(delta)
                        .min(track.duration_secs.saturating_sub(1));
                    self.elapsed_ms = self.elapsed.saturating_mul(1000);
                    self.playback_id += 1;
                    self.playback = PlaybackState::Loading;
                    self.buffering = true;
                }
            }
            Action::SeekTo(target) => {
                if let Some(track) = &self.opened
                    && !matches!(
                        self.playback,
                        PlaybackState::Stopped | PlaybackState::Error(_)
                    )
                {
                    self.elapsed = target.min(track.duration_secs.saturating_sub(1));
                    self.elapsed_ms = self.elapsed.saturating_mul(1000);
                    self.playback_id += 1;
                    self.playback = PlaybackState::Loading;
                    self.buffering = true;
                }
            }
            Action::StopPlayback => {
                self.pending_playlist_play = None;
                self.playback_id += 1;
                self.playback = PlaybackState::Stopped;
                self.stream_info = None;
                self.queue_generation = self.queue_generation.wrapping_add(1);
                self.queue.clear();
                self.notice = Some("Playback stopped. Queue cleared.".into());
                if self.view == View::Queue {
                    self.selected = None;
                }
                self.buffering = false;
            }
            Action::StreamMeta { id, info } => {
                if id == self.playback_id {
                    self.stream_info = Some(info);
                }
            }
            Action::PlaybackUpdate {
                id,
                state,
                elapsed_ms,
                buffering,
            } => {
                if id == self.playback_id && !matches!(self.playback, PlaybackState::Error(_)) {
                    let finished = state == PlaybackState::Finished;
                    self.playback = state;
                    self.elapsed_ms = elapsed_ms;
                    self.elapsed = elapsed_ms / 1000;
                    self.buffering = buffering;
                    if finished {
                        match self.repeat {
                            RepeatMode::Track if self.opened.is_some() => {
                                self.replay_current();
                            }
                            RepeatMode::Queue => {
                                if let Some(current) = self.opened.clone() {
                                    self.queue.push_back(current);
                                }
                                self.advance_queue();
                            }
                            _ => {
                                self.advance_queue();
                            }
                        }
                    }
                }
            }
            Action::Quit => self.quit = true,
            Action::Back if self.show_help => self.show_help = false,
            Action::Back if self.editing => self.editing = false,
            Action::Back if self.filter_editing => {
                self.clear_filter();
                self.selected = (self.result_count() > 0).then_some(0);
            }
            Action::Back if !self.list_filter.is_empty() => {
                self.clear_filter();
                self.selected = (self.result_count() > 0).then_some(0);
            }
            Action::Back if matches!(self.view, View::Queue | View::NowPlaying) => {
                self.view = View::Search;
                self.selected = self
                    .result_count()
                    .checked_sub(1)
                    .map(|last| self.selected.unwrap_or(0).min(last));
            }
            Action::Back if self.view == View::Search => {
                if self.search_provider == ProviderId::Invidious && !self.search_all {
                    self.quit = true;
                    return None;
                }
                self.view = View::Discover;
                self.selected = Some(0);
                self.request_id += 1;
                self.loading = false;
            }
            Action::Back => self.quit = true,
            Action::ToggleHelp => self.show_help = !self.show_help,
            Action::FocusSearch => {
                self.pending_playlist_play = None;
                self.view = View::Search;
                self.editing = true;
                self.filter_editing = false;
                self.selected = (self.result_count() > 0).then_some(0);
            }
            Action::FocusFilter => {
                if matches!(self.view, View::Search | View::Queue) {
                    self.editing = false;
                    self.filter_editing = true;
                    self.selected = (self.result_count() > 0).then_some(0);
                }
            }
            Action::Insert(c) => {
                if self.filter_editing {
                    self.list_filter.push(c);
                    self.selected = (self.result_count() > 0).then_some(0);
                } else {
                    self.query.push(c);
                }
            }
            Action::Backspace => {
                if self.filter_editing {
                    self.list_filter.pop();
                    self.selected = (self.result_count() > 0).then_some(0);
                } else {
                    self.query.pop();
                }
            }
            Action::ClearQuery => {
                if self.filter_editing {
                    self.list_filter.clear();
                    self.selected = (self.result_count() > 0).then_some(0);
                } else {
                    self.query.clear();
                }
            }
            Action::SubmitSearch => {
                if self.filter_editing {
                    self.filter_editing = false;
                    self.selected = (self.result_count() > 0).then_some(0);
                    return None;
                }
                self.collection = None;
                return self.browse(
                    if self.playlist_search {
                        BrowseKind::Playlists
                    } else {
                        BrowseKind::Tracks
                    },
                    self.query.trim().into(),
                );
            }
            Action::LoadMore => {
                if self.view == View::Search
                    && !self.showing_playlists
                    && !self.loading
                    && self.can_load_more
                    && !self.last_search_query.is_empty()
                {
                    self.request_id += 1;
                    self.loading = true;
                    self.search_page += 1;
                    self.notice = Some("Loading more results…".into());
                    return Some(SearchRequest {
                        provider: self.search_provider,
                        search_all: self.search_all,
                        id: self.request_id,
                        query: self.last_search_query.clone(),
                        kind: BrowseKind::Tracks,
                        page: self.search_page,
                    });
                }
            }
            Action::SearchFinished { id, result } if id == self.request_id => {
                self.loading = false;
                self.searched = true;
                match result {
                    Ok(tracks) => {
                        self.can_load_more = !tracks.is_empty()
                            && !self.last_search_query.is_empty()
                            && self.search_provider != ProviderId::Mock;
                        if self.view == View::Search {
                            self.selected = (!tracks.is_empty()).then_some(0);
                        }
                        self.tracks = tracks;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            Action::SearchFinished { .. } => {} // Ignore obsolete responses.
            Action::SearchPageFinished { id, result } if id == self.request_id => {
                self.loading = false;
                match result {
                    Ok(more) => {
                        let mut added = 0usize;
                        for track in more {
                            if !self
                                .tracks
                                .iter()
                                .any(|t| t.provider == track.provider && t.id == track.id)
                            {
                                self.tracks.push(track);
                                added += 1;
                            }
                        }
                        self.can_load_more = added > 0;
                        self.notice = Some(if added == 0 {
                            "No more results.".into()
                        } else {
                            format!("Loaded {added} more tracks.")
                        });
                    }
                    Err(error) => {
                        self.can_load_more = false;
                        self.notice = Some(error);
                    }
                }
            }
            Action::SearchPageFinished { .. } => {}
            Action::DiscoverGroup(direction) => {
                if self.view == View::Discover
                    && let Some(selected) = self.selected
                    && let Some((group, row)) =
                        DISCOVER_GROUPS
                            .iter()
                            .enumerate()
                            .find_map(|(group, (_, indices))| {
                                indices
                                    .iter()
                                    .position(|&index| index == selected)
                                    .map(|row| (group, row))
                            })
                {
                    let target = group
                        .saturating_add_signed(direction)
                        .min(DISCOVER_GROUPS.len() - 1);
                    let indices = DISCOVER_GROUPS[target].1;
                    self.selected = Some(indices[row.min(indices.len() - 1)]);
                }
            }
            Action::MoveDown => {
                if let Some(index) = self.selected {
                    self.selected = Some((index + 1).min(self.result_count().saturating_sub(1)));
                }
            }
            Action::MoveUp => {
                self.selected = self.selected.map(|i| i.saturating_sub(1));
            }
            Action::SelectRow(row) => {
                let count = self.result_count();
                if row < count {
                    self.selected = Some(row);
                }
            }
            Action::First => self.selected = (self.result_count() > 0).then_some(0),
            Action::Last => self.selected = self.result_count().checked_sub(1),
            Action::OpenTrack if self.view == View::Queue => {
                if let Some(index) = self.selected_queue_index()
                    && index < self.queue.len()
                {
                    self.queue.drain(..index);
                    if let Some(track) = self.queue.pop_front() {
                        self.clear_filter();
                        self.begin_playback(track);
                        self.view = View::NowPlaying;
                    }
                }
            }
            Action::OpenTrack if self.view == View::Discover => {
                if let Some(index) = self.selected {
                    self.collection = None;
                    if index == 0 {
                        self.collection = Some("For you · Flow".into());
                        return self.browse(BrowseKind::Flow, String::new());
                    }
                    if index == 1 {
                        self.collection = Some("Familiar · favorites (first 1,000)".into());
                        return self.browse(BrowseKind::Favorites, String::new());
                    }
                    if index == 2 {
                        self.collection = Some("Flow · excluding first 1,000 favorites".into());
                        return self.browse(BrowseKind::Discoveries, String::new());
                    }
                    if index == 3 {
                        self.collection = Some("Your playlists".into());
                        return self.browse(BrowseKind::Library, String::new());
                    }
                    self.playlist_search = true;
                    if let Some((_, query)) = DISCOVER.get(index) {
                        self.query = (*query).into();
                        if query.is_empty() {
                            self.view = View::Search;
                            self.editing = true;
                            self.showing_playlists = true;
                            self.tracks.clear();
                            self.playlists.clear();
                            self.selected = None;
                            self.searched = false;
                            self.error = None;
                        } else {
                            return self.browse(BrowseKind::Playlists, (*query).into());
                        }
                    }
                }
            }
            Action::OpenTrack if self.showing_playlists => {
                if let Some(playlist) = self
                    .selected_playlist_index()
                    .and_then(|i| self.playlists.get(i))
                    .cloned()
                {
                    self.collection = Some(format!("{} · first 1,000 tracks", playlist.title));
                    return self.browse(BrowseKind::Playlist(playlist.id), String::new());
                }
            }
            Action::OpenTrack => {
                if let Some(track) = self.selected_track().cloned() {
                    self.begin_playback(track);
                    self.view = View::NowPlaying;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track {
            provider: crate::provider::ProviderId::Mock,
            id: "mock:0".into(),
            title: "Title".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_secs: 123,
        }
    }

    fn named_track(id: &str) -> Track {
        Track {
            id: id.into(),
            ..track()
        }
    }

    #[test]
    fn queue_next_promotes_the_selected_entry_and_moves_follow_it() {
        let first = named_track("first");
        let second = named_track("second");
        let choice = named_track("choice");
        let mut app = App {
            tracks: vec![choice.clone()],
            selected: Some(0),
            queue: VecDeque::from([first.clone(), second.clone()]),
            ..App::default()
        };
        app.update(Action::QueueNext);
        app.update(Action::ShowQueue);
        app.update(Action::Last);
        app.update(Action::QueueNext);
        assert_eq!(app.queue, [second.clone(), choice.clone(), first.clone()]);
        assert_eq!(app.selected, Some(0));
        app.update(Action::MoveQueued(-1));
        app.update(Action::MoveQueued(1));
        app.update(Action::MoveQueued(1));
        app.update(Action::MoveQueued(1));
        assert_eq!(app.queue, [choice.clone(), first, second.clone()]);
        assert_eq!(app.selected, Some(2));
        app.update(Action::MoveQueued(-1));
        assert_eq!(app.queue.get(1), Some(&second));
        assert_eq!(app.selected, Some(1));
        assert_eq!(app.playback_id, 0);
        app.update(Action::NextTrack);
        assert_eq!(app.opened.as_ref(), Some(&choice));
        assert_eq!(app.selected, Some(0));
        app.update(Action::StopPlayback);
        assert_eq!(app.selected, None);
        app.update(Action::Back);
        assert_eq!(app.selected, Some(0));
    }

    #[test]
    fn previous_preserves_forward_queue_and_ignores_obsolete_finishes() {
        let first = Track {
            provider: ProviderId::Deezer,
            ..named_track("1")
        };
        let second = Track {
            provider: ProviderId::Invidious,
            ..named_track("1")
        };
        let third = named_track("3");
        let last = named_track("4");
        let mut app = App {
            tracks: vec![first.clone(), second.clone(), third.clone(), last.clone()],
            ..App::default()
        };
        app.update(Action::PlayAll);
        app.update(Action::SeekRelative(10));
        assert!(!app.has_previous());
        app.update(Action::PlaybackUpdate {
            id: app.playback_id,
            state: PlaybackState::Finished,
            elapsed_ms: 123000,
            buffering: false,
        });
        app.update(Action::NextTrack);
        let failed = app.playback_id;
        app.update(Action::PlaybackUpdate {
            id: failed,
            state: PlaybackState::Error("network".into()),
            elapsed_ms: 0,
            buffering: false,
        });
        app.update(Action::ShowQueue);
        app.update(Action::PreviousTrack);
        app.update(Action::PlaybackUpdate {
            id: failed,
            state: PlaybackState::Finished,
            elapsed_ms: 123000,
            buffering: false,
        });
        assert!(app.playback == PlaybackState::Loading);
        assert_eq!(app.opened.as_ref(), Some(&second));
        assert_eq!(app.queue, [third.clone(), last.clone()]);
        assert_eq!(app.selected, Some(1));
        app.update(Action::PreviousTrack);
        assert!(!app.has_previous());
        assert_eq!(app.opened.as_ref(), Some(&first));
        assert_eq!(app.queue, [second.clone(), third.clone(), last.clone()]);
        assert_eq!(app.selected, Some(2));
        let id = app.playback_id;
        app.update(Action::PreviousTrack);
        assert_eq!(app.playback_id, id);
        app.update(Action::NextTrack);
        assert_eq!(app.opened.as_ref(), Some(&second));
        assert_eq!(app.queue, [third, last]);
        assert_eq!(app.selected, Some(1));
    }

    #[test]
    fn history_is_bounded_and_restarting_a_track_adds_no_entry() {
        let mut app = App::default();
        for i in 0..=App::HISTORY_LIMIT + 2 {
            let track = named_track(&i.to_string());
            app.begin_playback(track.clone());
            app.begin_playback(track);
        }
        assert_eq!(app.history.len(), App::HISTORY_LIMIT);
        assert_eq!(app.history.front().unwrap().id, "2");
    }

    #[test]
    fn background_search_preserves_the_queue_cursor() {
        let mut app = App {
            queue: VecDeque::from([named_track("a"), named_track("b")]),
            ..App::default()
        };
        let request = app.update(Action::SubmitSearch).unwrap();
        app.update(Action::ShowQueue);
        app.update(Action::Last);
        app.update(Action::SearchFinished {
            id: request.id,
            result: Ok(vec![]),
        });
        assert_eq!(app.selected, Some(1));
        app.update(Action::QueueNext);
        assert_eq!(app.queue.front().unwrap().id, "b");
        app.update(Action::Back);
        assert_eq!(app.selected, None);
    }

    #[test]
    fn playing_a_single_result_keeps_the_lineup_but_play_all_replaces_it() {
        let first = named_track("start here");
        let second = named_track("up next");
        let last = named_track("already queued");
        let mut app = App {
            tracks: vec![first.clone(), second.clone()],
            selected: Some(1),
            queue: [last.clone()].into(),
            ..App::default()
        };
        app.update(Action::QueueNext);
        app.update(Action::First);
        app.update(Action::OpenTrack);
        assert_eq!(app.opened.as_ref(), Some(&first));
        assert_eq!(app.queue, [second.clone(), last]);
        app.update(Action::Back);
        app.update(Action::PlayAll);
        assert_eq!(app.opened.as_ref(), Some(&first));
        assert_eq!(app.queue, [second]);
    }

    #[test]
    fn pending_playlist_does_not_override_queue_edits_or_explicit_playback() {
        let first = named_track("first");
        let second = named_track("second");
        let fetched = named_track("playlist track");
        for choose_track in [false, true] {
            let mut app = App {
                queue: [first.clone(), second.clone()].into(),
                playlists: vec![Playlist {
                    id: "mix".into(),
                    title: "Mix".into(),
                    tracks: 1,
                }],
                showing_playlists: true,
                selected: Some(0),
                ..App::default()
            };
            let request = app.update(Action::ShufflePlay).unwrap();
            if choose_track {
                app.update(Action::NextTrack);
            } else {
                app.update(Action::ShowQueue);
                app.update(Action::Last);
            }
            let playback_id = app.playback_id;
            app.update(Action::BrowseFinished {
                id: request.id,
                result: Ok(BrowseResults::Tracks(vec![fetched.clone()])),
            });
            assert_eq!(app.playback_id, playback_id);
            assert_eq!(app.tracks.as_slice(), std::slice::from_ref(&fetched));
            if choose_track {
                assert_eq!(app.opened.as_ref(), Some(&first));
                assert_eq!(app.queue.len(), 1);
                assert_eq!(app.queue.front(), Some(&second));
            } else {
                assert!(app.view == View::Queue);
                assert_eq!(app.selected, Some(1));
                assert_eq!(app.queue, [first.clone(), second.clone()]);
            }
        }
    }

    #[test]
    fn mixed_queue_preserves_provider_even_when_ids_match() {
        let mut deezer = track();
        deezer.provider = crate::provider::ProviderId::Deezer;
        let mut invidious = deezer.clone();
        invidious.provider = crate::provider::ProviderId::Invidious;
        let mut app = App {
            tracks: vec![deezer.clone(), invidious.clone()],
            selected: Some(0),
            ..App::default()
        };
        app.update(Action::PlayAll);
        assert_eq!(app.opened.as_ref(), Some(&deezer));
        app.tracks.clear();
        app.update(Action::NextTrack);
        assert_eq!(app.opened.as_ref(), Some(&invidious));
        app.update(Action::TogglePause);
        app.update(Action::SeekRelative(10));
        assert!(app.pause_requested);
        assert_eq!(app.opened.as_ref(), Some(&invidious));
        app.update(Action::StopPlayback);
        assert!(app.queue.is_empty());
    }

    #[test]
    fn provider_switch_invalidates_search_but_preserves_player_and_queue() {
        let mut app = App {
            providers: vec![ProviderId::Deezer, ProviderId::Invidious],
            tracks: vec![track(), track()],
            ..App::default()
        };
        app.update(Action::PlayAll);
        let playing = app.opened.clone();
        let playback_id = app.playback_id;
        let request = app.update(Action::SubmitSearch).unwrap();
        assert_eq!(request.provider, ProviderId::Deezer);
        app.update(Action::CycleProvider);
        app.update(Action::SearchFinished {
            id: request.id,
            result: Ok(vec![track()]),
        });
        assert!(app.tracks.is_empty());
        assert_eq!(app.opened, playing);
        assert_eq!(app.playback_id, playback_id);
        assert_eq!(app.queue.len(), 1);
        assert_eq!(app.search_provider, ProviderId::Invidious);
        app.update(Action::ToggleSearchKind);
        assert!(!app.playlist_search);
        app.update(Action::Discover);
        assert!(app.view == View::Search);
        let request = app.update(Action::SubmitSearch).unwrap();
        assert_eq!(request.provider, ProviderId::Invidious);
        assert!(matches!(request.kind, BrowseKind::Tracks));
    }

    #[test]
    fn discovery_groups_preserve_rows_clamp_and_open_the_correct_query() {
        let mut app = App::default();
        app.update(Action::Discover);
        app.selected = Some(3);
        app.update(Action::DiscoverGroup(1));
        assert_eq!(app.selected, Some(7));
        let request = app.update(Action::OpenTrack).unwrap();
        assert_eq!(request.query, "jazz");
        app.update(Action::Discover);
        app.selected = Some(16);
        app.update(Action::DiscoverGroup(-1));
        assert_eq!(app.selected, Some(9));
        app.update(Action::DiscoverGroup(-1));
        assert_eq!(app.selected, Some(17));
        app.update(Action::DiscoverGroup(-1));
        assert_eq!(app.selected, Some(17));
        let mut indices: Vec<_> = DISCOVER_GROUPS
            .iter()
            .flat_map(|(_, indices)| indices.iter().copied())
            .collect();
        indices.sort_unstable();
        assert_eq!(indices, (0..DISCOVER.len()).collect::<Vec<_>>());
    }

    #[test]
    fn volume_steps_mute_and_restore() {
        let mut app = App::default();
        assert_eq!(app.volume.effective(), 1.0);
        app.update(Action::VolumeDown);
        assert!((app.volume.effective() - 0.95).abs() < 1e-6);
        app.update(Action::ToggleMute);
        assert!(app.volume.is_muted());
        assert_eq!(app.volume.effective(), 0.0);
        assert_eq!(app.volume.percent(), 0);
        app.update(Action::ToggleMute);
        assert!(!app.volume.is_muted());
        assert!((app.volume.effective() - 0.95).abs() < 1e-6);
        // Stepping up while muted unmutes and raises from the remembered level.
        app.update(Action::ToggleMute);
        app.update(Action::VolumeUp);
        assert!(!app.volume.is_muted());
        assert!((app.volume.effective() - 1.0).abs() < 1e-6);
        for _ in 0..5 {
            app.update(Action::VolumeUp);
        }
        assert_eq!(app.volume.effective(), 1.0);
    }

    #[test]
    fn seek_clamps_preserves_pause_and_rejects_old_events() {
        let mut app = App {
            tracks: vec![track()],
            selected: Some(0),
            ..App::default()
        };
        app.update(Action::OpenTrack);
        app.update(Action::TogglePause);
        let old_id = app.playback_id;
        app.update(Action::SeekRelative(500));
        assert_eq!(app.elapsed, 122);
        assert!(app.pause_requested);
        app.update(Action::PlaybackUpdate {
            id: old_id,
            state: PlaybackState::Playing,
            elapsed_ms: 1000,
            buffering: false,
        });
        assert_eq!(app.elapsed, 122);
        app.update(Action::LyricsFinished {
            id: old_id,
            result: Ok(Default::default()),
        });
        assert!(app.lyrics.is_none());
        app.update(Action::SeekRelative(-500));
        assert_eq!(app.elapsed, 0);
        app.update(Action::TogglePause);
        assert!(!app.pause_requested);
    }

    #[test]
    fn stop_cancels_pending_playlist_autoplay() {
        let mut app = App {
            pending_playlist_play: Some(true),
            ..App::default()
        };
        app.update(Action::StopPlayback);
        app.update(Action::BrowseFinished {
            id: app.request_id,
            result: Ok(BrowseResults::Tracks(vec![track()])),
        });
        assert!(app.opened.is_none());
        assert!(app.playback == PlaybackState::Stopped);
    }

    #[test]
    fn player_shortcut_and_shuffle_preserve_the_selected_set() {
        let tracks: Vec<_> = (0..8)
            .map(|i| {
                let mut t = track();
                t.id = i.to_string();
                t
            })
            .collect();
        let mut app = App {
            tracks,
            selected: Some(0),
            ..App::default()
        };
        app.update(Action::ShufflePlay);
        let mut ids = vec![app.opened.as_ref().unwrap().id.clone()];
        ids.extend(app.queue.iter().map(|t| t.id.clone()));
        ids.sort();
        assert_eq!(ids, (0..8).map(|i| i.to_string()).collect::<Vec<_>>());
        let playing_id = app.playback_id;
        app.update(Action::ShowQueue);
        app.update(Action::RemoveQueued);
        assert_eq!(app.queue.len(), 6);
        app.update(Action::ShowPlayer);
        assert!(app.view == View::NowPlaying);
        assert_eq!(app.playback_id, playing_id);
    }
    #[test]
    fn playlist_play_shortcut_loads_then_starts_the_queue() {
        let mut app = App {
            showing_playlists: true,
            playlists: vec![Playlist {
                id: "42".into(),
                title: "Mix".into(),
                tracks: 2,
            }],
            selected: Some(0),
            ..App::default()
        };
        let request = app.update(Action::PlayAll).unwrap();
        assert!(app.opened.is_none());
        app.update(Action::BrowseFinished {
            id: request.id,
            result: Ok(BrowseResults::Tracks(vec![track(), track()])),
        });
        assert!(app.view == View::NowPlaying);
        assert_eq!(app.queue.len(), 1);
    }
    #[test]
    fn play_all_advances_its_snapshot_even_after_browsing_elsewhere() {
        let mut second = track();
        second.id = "second".into();
        let mut app = App {
            tracks: vec![track(), second.clone()],
            selected: Some(0),
            ..App::default()
        };
        app.update(Action::PlayAll);
        assert_eq!(app.queue.len(), 1);
        let id = app.playback_id;
        app.update(Action::Discover);
        app.tracks.clear();
        app.update(Action::PlaybackUpdate {
            id,
            state: PlaybackState::Finished,
            elapsed_ms: 123,
            buffering: false,
        });
        assert_eq!(app.opened.as_ref().unwrap().id, "second");
        assert!(app.view == View::Discover);
        assert!(app.playback == PlaybackState::Loading);
        app.update(Action::PlaybackUpdate {
            id,
            state: PlaybackState::Error("old".into()),
            elapsed_ms: 0,
            buffering: false,
        });
        assert!(app.playback == PlaybackState::Loading);
        app.update(Action::StopPlayback);
        assert!(app.queue.is_empty());
    }
    #[test]
    fn genre_opens_playlist_search_and_enter_inspects_before_playing() {
        let mut app = App::default();
        app.update(Action::Discover);
        app.selected = Some(4);
        let request = app.update(Action::OpenTrack).unwrap();
        assert!(matches!(request.kind, BrowseKind::Playlists));
        assert_eq!(request.query, "hip hop");
        app.update(Action::BrowseFinished {
            id: request.id,
            result: Ok(BrowseResults::Playlists(vec![Playlist {
                id: "42".into(),
                title: "Rap".into(),
                tracks: 2,
            }])),
        });
        let request = app.update(Action::OpenTrack).unwrap();
        assert!(matches!(request.kind, BrowseKind::Playlist(id) if id == "42"));
        assert!(app.opened.is_none());
    }
    #[test]
    fn stopped_and_replaced_tracks_ignore_late_playback_updates() {
        let mut app = App {
            tracks: vec![track()],
            selected: Some(0),
            ..App::default()
        };
        app.update(Action::OpenTrack);
        let old = app.playback_id;
        app.update(Action::StopPlayback);
        app.update(Action::PlaybackUpdate {
            id: old,
            state: PlaybackState::Playing,
            elapsed_ms: 10,
            buffering: false,
        });
        assert!(app.playback == PlaybackState::Stopped);
        app.update(Action::OpenTrack);
        app.update(Action::PlaybackUpdate {
            id: old,
            state: PlaybackState::Error("obsolete".into()),
            elapsed_ms: 0,
            buffering: false,
        });
        assert!(app.playback == PlaybackState::Loading);
        app.update(Action::PlaybackUpdate {
            id: app.playback_id,
            state: PlaybackState::Error("network".into()),
            elapsed_ms: 0,
            buffering: false,
        });
        app.update(Action::PlaybackUpdate {
            id: app.playback_id,
            state: PlaybackState::Finished,
            elapsed_ms: 10,
            buffering: false,
        });
        assert!(matches!(app.playback, PlaybackState::Error(_)));
    }
    #[test]
    fn newer_search_wins_even_if_old_response_arrives_last() {
        let mut app = App::default();
        let old = app.update(Action::SubmitSearch).unwrap().id;
        let new = app.update(Action::SubmitSearch).unwrap().id;
        app.update(Action::SearchFinished {
            id: new,
            result: Ok(vec![track()]),
        });
        app.update(Action::SearchFinished {
            id: old,
            result: Err("obsolete".into()),
        });
        assert_eq!(app.tracks.len(), 1);
        assert!(!app.loading);
        assert!(app.error.is_none());
    }

    #[test]
    fn navigation_handles_empty_results_and_boundaries() {
        let mut app = App::default();
        for action in [
            Action::MoveDown,
            Action::MoveUp,
            Action::Last,
            Action::OpenTrack,
        ] {
            app.update(action);
        }
        assert!(app.selected.is_none());
        let id = app.update(Action::SubmitSearch).unwrap().id;
        app.update(Action::SearchFinished {
            id,
            result: Ok(vec![track(), track()]),
        });
        for _ in 0..5 {
            app.update(Action::MoveDown);
        }
        assert_eq!(app.selected, Some(1));
        app.update(Action::First);
        app.update(Action::MoveUp);
        assert_eq!(app.selected, Some(0));
        app.update(Action::OpenTrack);
        assert!(app.opened.is_some());
        app.update(Action::Back);
        assert!(app.view == View::Search);
        assert!(!app.quit);
    }

    #[test]
    fn failed_search_recovers_and_unicode_backspace_is_safe() {
        let mut app = App::default();
        app.update(Action::Insert('é'));
        app.update(Action::Backspace);
        assert!(app.query.is_empty());
        let id = app.update(Action::SubmitSearch).unwrap().id;
        app.update(Action::SearchFinished {
            id,
            result: Err("Unavailable".into()),
        });
        assert!(!app.loading);
        assert!(app.error.is_some());
        let id = app.update(Action::SubmitSearch).unwrap().id;
        app.update(Action::SearchFinished {
            id,
            result: Ok(vec![]),
        });
        assert!(app.error.is_none());
        assert!(app.selected.is_none());
    }

    #[test]
    fn repeat_modes_and_clear_or_shuffle_queue_preserve_current_track() {
        let a = named_track("a");
        let b = named_track("b");
        let c = named_track("c");
        let mut app = App {
            opened: Some(a.clone()),
            playback: PlaybackState::Playing,
            playback_id: 1,
            queue: VecDeque::from([b.clone(), c.clone()]),
            ..Default::default()
        };

        // Shuffle upcoming queue keeps current track playing.
        app.update(Action::ShuffleQueue);
        assert_eq!(app.opened.as_ref(), Some(&a));
        assert_eq!(app.playback_id, 1);
        assert_eq!(app.queue.len(), 2);

        // Repeat::Track replays the current track on finish.
        app.update(Action::CycleRepeat); // Queue
        assert_eq!(app.repeat, RepeatMode::Queue);
        app.update(Action::CycleRepeat); // Track
        assert_eq!(app.repeat, RepeatMode::Track);
        app.update(Action::PlaybackUpdate {
            id: 1,
            state: PlaybackState::Finished,
            elapsed_ms: 123_000,
            buffering: false,
        });
        assert_eq!(app.opened.as_ref(), Some(&a));
        assert_eq!(app.playback_id, 2);
        assert!(matches!(app.playback, PlaybackState::Loading));

        // Repeat::Queue re-enqueues the finished track at the back.
        app.repeat = RepeatMode::Queue;
        app.queue = VecDeque::from([b.clone()]);
        app.update(Action::PlaybackUpdate {
            id: 2,
            state: PlaybackState::Finished,
            elapsed_ms: 123_000,
            buffering: false,
        });
        assert_eq!(app.opened.as_ref(), Some(&b));
        assert_eq!(app.queue.back(), Some(&a));

        // ClearQueue empties upcoming tracks without stopping playback.
        let playing_id = app.playback_id;
        app.update(Action::ClearQueue);
        assert!(app.queue.is_empty());
        assert_eq!(app.opened.as_ref(), Some(&b));
        assert_eq!(app.playback_id, playing_id);
    }

    #[test]
    fn list_filter_combined_provider_cycle_pagination_and_seek_to_work() {
        let mut app = App {
            providers: vec![ProviderId::Deezer, ProviderId::Invidious],
            search_provider: ProviderId::Deezer,
            ..Default::default()
        };
        app.update(Action::CycleProvider);
        assert_eq!(app.search_provider, ProviderId::Invidious);
        assert!(!app.search_all);
        app.update(Action::CycleProvider);
        assert!(app.search_all);
        assert_eq!(app.search_label(), "All (Deezer + Invidious)");
        app.update(Action::CycleProvider);
        assert!(!app.search_all);
        assert_eq!(app.search_provider, ProviderId::Deezer);

        // Search + pagination deduplicates tracks.
        app.query = "jazz".into();
        let req = app.update(Action::SubmitSearch).unwrap();
        let mut first = named_track("1");
        first.title = "Blue Train".into();
        let mut second = named_track("2");
        second.title = "Autumn Leaves".into();
        app.update(Action::SearchFinished {
            id: req.id,
            result: Ok(vec![first.clone(), second.clone()]),
        });
        assert!(app.can_load_more);
        let page_req = app.update(Action::LoadMore).unwrap();
        assert_eq!(page_req.page, 1);
        let mut third = named_track("3");
        third.title = "So What".into();
        app.update(Action::SearchPageFinished {
            id: page_req.id,
            result: Ok(vec![second.clone(), third.clone()]),
        });
        assert_eq!(app.tracks.len(), 3);

        // List filter narrows visible tracks and maps selection back cleanly.
        app.update(Action::FocusFilter);
        for ch in "autumn".chars() {
            app.update(Action::Insert(ch));
        }
        assert_eq!(app.filtered_track_indices(), vec![1]);
        assert_eq!(app.selected_track(), Some(&second));
        app.update(Action::SubmitSearch); // Exits filter editing, keeps filter.
        assert!(!app.filter_editing);
        assert_eq!(app.list_filter, "autumn");
        app.update(Action::OpenTrack);
        assert_eq!(app.opened.as_ref(), Some(&second));
        app.playback = PlaybackState::Playing;
        app.update(Action::SeekTo(45));
        assert_eq!(app.elapsed, 45);
        assert!(matches!(app.playback, PlaybackState::Loading));
    }
}
