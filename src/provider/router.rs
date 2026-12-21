//! Provider routing belongs here, never in the player or queue.
use super::{
    BrowseKind, BrowseResults, Lyrics, MusicProvider, ProviderId, Track, deezer::DeezerProvider,
    invidious::AutomaticProvider, mock::MockProvider,
};
use std::sync::{Arc, atomic::AtomicBool};
use tokio::sync::mpsc;

#[derive(Default)]
pub struct Providers {
    pub deezer: Option<DeezerProvider>,
    pub invidious: Option<AutomaticProvider>,
    pub mock: bool,
}
impl Providers {
    pub fn available(&self) -> Vec<ProviderId> {
        if self.mock {
            return vec![ProviderId::Mock];
        }
        let mut ids = Vec::new();
        if self.deezer.is_some() {
            ids.push(ProviderId::Deezer);
        }
        if self.invidious.is_some() {
            ids.push(ProviderId::Invidious);
        }
        ids
    }
    fn deezer(&self) -> Result<&DeezerProvider, String> {
        self.deezer
            .as_ref()
            .ok_or_else(|| "Deezer is not connected. Start melimo --login to enable it.".into())
    }
    fn invidious(&self) -> Result<&AutomaticProvider, String> {
        self.invidious.as_ref().ok_or_else(|| {
            "Invidious is disabled. Configure [invidious] and restart Mélimo.".into()
        })
    }
    #[cfg(test)]
    pub async fn search(&self, provider: ProviderId, query: String) -> Result<Vec<Track>, String> {
        self.search_page(provider, false, query, 0).await
    }

    pub async fn search_page(
        &self,
        provider: ProviderId,
        search_all: bool,
        query: String,
        page: usize,
    ) -> Result<Vec<Track>, String> {
        if search_all && !self.mock {
            return self.search_combined(query, page).await;
        }
        match provider {
            ProviderId::Deezer => self
                .deezer()?
                .search_page(query, page.saturating_mul(50))
                .await
                .map_err(|e| e.to_string()),
            ProviderId::Invidious => {
                self.invidious()?
                    .search_tracks_page(query, page.saturating_add(1))
                    .await
            }
            ProviderId::Mock if self.mock => {
                if page > 0 {
                    Ok(Vec::new())
                } else {
                    MockProvider.search_tracks(query).await
                }
            }
            ProviderId::Mock => Err("Offline demo is not enabled.".into()),
        }
    }

    async fn search_combined(&self, query: String, page: usize) -> Result<Vec<Track>, String> {
        let deezer_fut = async {
            match &self.deezer {
                Some(d) => d
                    .search_page(query.clone(), page.saturating_mul(50))
                    .await
                    .map_err(|e| e.to_string()),
                None => Err("Deezer is not connected.".into()),
            }
        };
        let invidious_fut = async {
            match &self.invidious {
                Some(i) => {
                    i.search_tracks_page(query.clone(), page.saturating_add(1))
                        .await
                }
                None => Err("Invidious is disabled.".into()),
            }
        };
        let (dz, inv) = tokio::join!(deezer_fut, invidious_fut);
        match (dz, inv) {
            (Ok(a), Ok(b)) => Ok(interleave(a, b)),
            (Ok(a), Err(_)) => Ok(a),
            (Err(_), Ok(b)) => Ok(b),
            (Err(e1), Err(e2)) => Err(format!("Deezer: {e1} · Invidious: {e2}")),
        }
    }
    pub async fn browse(
        &self,
        provider: ProviderId,
        kind: BrowseKind,
        query: String,
    ) -> Result<BrowseResults, String> {
        match provider {
            ProviderId::Deezer => self.deezer()?.browse(kind, query).await,
            ProviderId::Mock if self.mock => MockProvider.browse(kind, query).await,
            _ => Err("Discovery and playlists are unavailable for this provider. Use / to search videos.".into()),
        }
    }
    #[cfg(test)]
    pub async fn stream(&self, item: Track, audio: mpsc::Sender<Vec<u8>>) -> Result<(), String> {
        self.stream_from(item, 0, None, audio).await
    }

    pub async fn stream_from(
        &self,
        item: Track,
        offset_secs: u64,
        range_honored: Option<Arc<AtomicBool>>,
        audio: mpsc::Sender<Vec<u8>>,
    ) -> Result<(), String> {
        match item.provider {
            ProviderId::Deezer => self
                .deezer()?
                .stream_from(item.id, offset_secs, range_honored, audio)
                .await
                .map_err(|e| e.to_string()),
            ProviderId::Invidious => self.invidious()?.stream(&item, audio).await,
            ProviderId::Mock => MockProvider.stream_track(item.id, audio).await,
        }
    }
    pub async fn lyrics(&self, item: Track) -> Result<Lyrics, String> {
        if item.provider != ProviderId::Deezer {
            return Err("Lyrics are unavailable for this provider.".into());
        }
        self.deezer()?.lyrics(item.id).await
    }
    pub async fn toggle_favorite(&self, item: Track) -> Result<bool, String> {
        if item.provider != ProviderId::Deezer {
            return Err("Favorites are unavailable for this provider.".into());
        }
        self.deezer()?.toggle_favorite(item.id).await
    }
    pub async fn reauthenticate(&self, arl: crate::config::Arl) -> Result<(), String> {
        self.deezer()?.reauthenticate(arl).await
    }
}

fn interleave<T>(a: Vec<T>, b: Vec<T>) -> Vec<T> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let mut ia = a.into_iter();
    let mut ib = b.into_iter();
    loop {
        match (ia.next(), ib.next()) {
            (Some(x), Some(y)) => {
                out.push(x);
                out.push(y);
            }
            (Some(x), None) => {
                out.push(x);
                out.extend(ia);
                break;
            }
            (None, Some(y)) => {
                out.push(y);
                out.extend(ib);
                break;
            }
            (None, None) => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn unsupported_operations_never_fall_through_to_another_provider() {
        let providers = Providers {
            mock: true,
            ..Default::default()
        };
        assert_eq!(providers.available(), [ProviderId::Mock]);
        assert_eq!(
            providers
                .search(ProviderId::Mock, String::new())
                .await
                .unwrap()
                .len(),
            8
        );
        assert!(
            providers
                .search(ProviderId::Invidious, "test".into())
                .await
                .unwrap_err()
                .contains("disabled")
        );
        let mut item = MockProvider
            .search_tracks(String::new())
            .await
            .unwrap()
            .remove(0);
        item.provider = ProviderId::Invidious;
        assert!(providers.lyrics(item.clone()).await.is_err());
        assert!(providers.toggle_favorite(item.clone()).await.is_err());
        let (tx, _rx) = mpsc::channel(1);
        assert!(
            providers
                .stream(item, tx)
                .await
                .unwrap_err()
                .contains("disabled")
        );
    }
}
