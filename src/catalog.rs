use super::*;

const COLLECTIONS: &str = "/api/v1/boostore/applications/collections";

#[derive(Default)]
pub(super) struct Catalog {
    games: Vec<Game>,
    collection: Option<String>,
    page: usize,
    more: bool,
    error: Option<&'static str>,
    detail: Option<String>,
    synced: Option<Instant>,
    retry: Option<Instant>,
    queued: Option<usize>,
    last_page: Vec<Game>,
}

pub(super) struct CatalogPage {
    collection: String,
    games: Vec<Game>,
    more: bool,
}

pub struct View<'a> {
    pub games: &'a [Game],
    pub error: Option<&'static str>,
    pub detail: Option<&'a str>,
    pub age: u64,
    pub loading: bool,
    pub more: bool,
}

fn collection(raw: &str, kind: usize) -> Result<String> {
    let data = json::parse(raw).map_err(|_| INVALID)?;
    let entries = array(&data, 0).ok_or(INVALID)?;
    let mut fallback = None;
    for entry in entries.members() {
        let mut matched = false;
        let mut exact = false;
        for key in ["name", "title", "collectionName", "slug"] {
            let Some(label) = entry[key].as_str() else {
                continue;
            };
            let normalized = label
                .to_ascii_lowercase()
                .replace('&', "and")
                .replace([' ', '-', '_'], "");
            if kind == crate::LIBRARY && normalized == "library" {
                matched = true;
                exact = true;
            }
            if kind == crate::INSTALL
                && matches!(
                    normalized.as_str(),
                    "install" | "installandplay" | "installplay"
                )
            {
                matched = true;
                exact |= normalized != "install";
            }
        }
        if !matched {
            continue;
        }
        for key in ["id", "collectionId", "value"] {
            let v = &entry[key];
            let Some(id) = v
                .as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(str::to_owned))
            else {
                continue;
            };
            if id.is_empty()
                || id.len() > 128
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            {
                continue;
            }
            if exact {
                return Ok(id);
            }
            fallback = Some(id);
            break;
        }
    }
    fallback.ok_or(if kind == crate::INSTALL {
        "Install & Play koleksiyonu bulunamadı."
    } else {
        "Library koleksiyonu bulunamadı."
    })
}

pub(super) fn fetch(
    session: &mut Session,
    kind: usize,
    page: usize,
    known: Option<String>,
    mut send: impl FnMut(&str, Option<&str>, Option<&Session>) -> Result<(u16, String)>,
) -> Result<CatalogPage> {
    let mut renewed = false;
    let id = if let Some(id) = known {
        id
    } else {
        let raw = get_json(session, COLLECTIONS, &mut renewed, &mut send)?;
        collection(&raw, kind)?
    };
    // Never request the unfiltered catalog if the named collection was absent.
    let path =
        format!("/api/v1/boostore/applications?collection={id}&page={page}&paginate={PAGE_SIZE}");
    let raw = get_json(session, &path, &mut renewed, &mut send)?;
    let (games, more) = page_titles(&raw)?;
    Ok(CatalogPage {
        collection: id,
        games,
        more,
    })
}

impl Catalog {
    pub(super) fn finish(
        &mut self,
        page: usize,
        result: Result<CatalogPage>,
        detail: Option<(u16, String)>,
    ) {
        self.queued = None;
        match result {
            Ok(batch) => {
                self.error = None;
                self.detail = None;
                self.retry = None;
                self.synced = Some(Instant::now());
                if page == 1 {
                    self.games.clear();
                } else if self.last_page == batch.games {
                    self.more = false;
                    return;
                }
                self.collection = Some(batch.collection);
                self.page = page;
                self.more = batch.more && !batch.games.is_empty();
                self.games.extend_from_slice(&batch.games);
                self.last_page = batch.games;
            }
            Err(err) => {
                self.error = Some(err);
                self.retry = match detail.as_ref().map(|x| x.0) {
                    Some(429) => Some(Instant::now() + Duration::from_secs(300)),
                    Some(400..=499) => None,
                    _ => Some(Instant::now() + SYNC_INTERVAL),
                };
                self.detail = detail.map(|x| x.1);
            }
        }
    }
}

impl Account {
    pub fn view(&self, kind: usize) -> View<'_> {
        if kind == crate::MY {
            return View {
                games: self.library.as_deref().unwrap_or_default(),
                error: self.error,
                detail: self.diagnostic.as_deref(),
                age: self.sync_age().unwrap_or(0),
                loading: self.loading_library() || self.library.is_none() && self.error.is_none(),
                more: false,
            };
        }
        let c = &self.catalogs[slot(kind)];
        View {
            games: &c.games,
            error: c.error,
            detail: c.detail.as_deref(),
            age: c.synced.map_or(0, |s| s.elapsed().as_secs()),
            loading: self.fetching == Some(kind)
                || c.queued.is_some()
                || c.synced.is_none() && c.error.is_none(),
            more: c.more,
        }
    }
    pub fn select(&mut self, kind: usize) {
        self.selected = kind;
        if kind == crate::MY {
            self.on_library_open();
        }
    }
    pub fn manual_sync(&mut self) {
        if self.selected == crate::MY {
            self.next_sync = Some(Instant::now());
            return;
        }
        if self.fetching != Some(self.selected) {
            self.catalogs[slot(self.selected)].queued = Some(1);
        }
    }
    pub fn prefetch(&mut self, offset: usize) {
        if self.selected == crate::MY || self.fetching == Some(self.selected) {
            return;
        }
        let c = &mut self.catalogs[slot(self.selected)];
        if c.more
            && c.error.is_none()
            && c.queued.is_none()
            && offset + 2 * crate::CLOUD_ROWS >= c.games.len()
        {
            c.queued = Some(c.page + 1);
        }
    }
    pub(super) fn schedule(&mut self) {
        if !self.connected() || self.pending.is_some() {
            return;
        }
        if self.cooldown.is_some_and(|t| t > Instant::now()) {
            if let Some(d) = self.details.as_mut().filter(|d| d.waiting) {
                d.waiting = false;
                d.message =
                    Some("Boosteroid istek sınırına ulaşıldı. Birkaç dakika sonra tekrar dene.");
            }
            return;
        }
        if let Some(id) = self
            .details
            .as_ref()
            .filter(|d| d.waiting)
            .and_then(|d| d.game.id)
        {
            self.start_request(None, Some(id));
            return;
        }
        if self.due(false) {
            self.refresh();
            return;
        }
        for kind in [self.selected, crate::LIBRARY, crate::INSTALL] {
            if kind == crate::MY {
                continue;
            }
            let c = &self.catalogs[slot(kind)];
            let initial = c.error.is_none() && c.synced.is_none();
            let retry = c.retry.is_some_and(|at| Instant::now() >= at);
            let update = c.error.is_none()
                && c.page == 1
                && c.synced.is_some_and(|at| at.elapsed() >= SYNC_INTERVAL);
            if let Some(page) = c
                .queued
                .or_else(|| (initial || retry || update).then_some(1))
            {
                self.start_request(
                    Some((
                        kind,
                        page,
                        if page > 1 { c.collection.clone() } else { None },
                    )),
                    None,
                );
                return;
            }
        }
    }
}
fn slot(kind: usize) -> usize {
    match kind {
        crate::LIBRARY => 0,
        crate::INSTALL => 1,
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{INSTALL, LIBRARY, MY};
    const LIST: &str = r#"{"data":{"collections":[{"id":"31","name":"Library"},{"id":76,"slug":"install"},{"id":53,"name":"Install & Play"}]}}"#;
    fn user() -> Session {
        Session::parse(r#"{"access_token":"unit"}"#, None).unwrap()
    }
    #[test]
    fn use_service_ids_and_only_requested_collection() {
        for (kind, id) in [(LIBRARY, "31"), (INSTALL, "53")] {
            let mut session = user();
            let result=fetch(&mut session,kind,1,None,|path,body,auth|{
                assert!(auth.is_some() && body.is_none());
                if path==COLLECTIONS{return Ok((200,LIST.to_owned()))}
                assert_eq!(path,format!("/api/v1/boostore/applications?collection={id}&page=1&paginate=50"));
                Ok((200,r#"{"data":{"applications":[{"app":{"displayName":"A"}},{"item":{"title":"B"}}]}}"#.into()))
            }).unwrap();
            assert_eq!(result.games, ["A", "B"]);
        }
        assert_eq!(
            collection(r#"[{"name":"Install","collectionId":88}]"#, INSTALL),
            Ok("88".into())
        );
    }
    #[test]
    fn absent_install_cannot_return_generic_catalog() {
        let mut session = user();
        let response = fetch(&mut session, INSTALL, 1, None, |path, _, _| {
            assert_eq!(path, COLLECTIONS);
            Ok((
                200,
                r#"[{"name":"Library","id":8},{"name":"Install","id":"1&page=4"}]"#.into(),
            ))
        });
        assert!(response.is_err());
    }
    #[test]
    fn distinct_lists_and_paging() {
        let mut account = Account {
            session: Some(user()),
            library: Some(vec!["Mine".into()]),
            ..Account::default()
        };
        for (kind, name) in [(LIBRARY, "Catalog"), (INSTALL, "Install game")] {
            account.catalogs[slot(kind)].finish(
                1,
                Ok(CatalogPage {
                    collection: kind.to_string(),
                    games: vec![name.into()],
                    more: true,
                }),
                None,
            );
        }
        account.select(INSTALL);
        account.prefetch(0);
        assert_eq!(account.catalogs[1].queued, Some(2));
        account.catalogs[1].finish(
            2,
            Ok(CatalogPage {
                collection: "2".into(),
                games: vec!["Second".into()],
                more: false,
            }),
            None,
        );
        assert_eq!(account.view(INSTALL).games, ["Install game", "Second"]);
        assert_eq!(account.view(LIBRARY).games, ["Catalog"]);
        assert_eq!(account.view(MY).games, ["Mine"]);
        account.toggle();
        for kind in [INSTALL, MY, LIBRARY] {
            assert!(account.view(kind).games.is_empty())
        }
    }
}
