use super::*;

// A title alone is not a launch key: multiple stores can publish the same game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Game {
    pub id: Option<u64>,
    pub name: String,
    pub store: String,
    #[cfg(any(windows, target_os = "macos"))]
    pub cover:String,
    pub genre: String,
    pub publisher: String,
    pub description: String,
}
fn plain(raw: &str, limit: usize) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in raw.chars().take(limit * 4) {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                text.push(' ')
            }
            _ if !inside && (!c.is_control() || c.is_whitespace()) => text.push(c),
            _ => (),
        }
    }
    text.replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&#39;", "’")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}
fn names(value: &JsonValue, limit: usize) -> String {
    if value.is_array() {
        return value
            .members()
            .take(5)
            .filter_map(|entry| {
                entry
                    .as_str()
                    .or_else(|| entry["name"].as_str())
                    .or_else(|| entry["title"].as_str())
            })
            .map(|s| plain(s, limit))
            .collect::<Vec<_>>()
            .join(", ");
    }
    plain(
        value
            .as_str()
            .or_else(|| value["name"].as_str())
            .or_else(|| value["title"].as_str())
            .unwrap_or(""),
        limit,
    )
}
const STORE_KEYS: &[&str] = &[
    "store",
    "stores",
    "storeName",
    "store_name",
    "storeTitle",
    "store_title",
    "gameStore",
    "game_store",
    "gameStores",
    "game_stores",
    "applicationStore",
    "application_store",
    "launcher",
    "launchers",
    "launcherName",
    "launcher_name",
    "platform",
    "platforms",
    "platformName",
    "platform_name",
    "gamePlatform",
    "game_platform",
    "distribution",
    "distributions",
    "provider",
    "providers",
    "retailer",
    "retailers",
    "drm",
    "client",
    "clients",
    "vendor",
    "marketplace",
];

const STORE_HINT_KEYS: &[&str] = &[
    "storeIcon",
    "store_icon",
    "launcherIcon",
    "launcher_icon",
    "platformIcon",
    "platform_icon",
    "icons",
    "badges",
    "tags",
    "labels",
];

fn match_known_store_exact(raw: &str) -> Option<&'static str> {
    let norm = raw
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match norm.as_str() {
        "steam" => Some("Steam"),
        "epic" | "epic games" | "epic games store" | "epicgames" | "egs" => Some("Epic Games"),
        "rockstar"
        | "rockstar games"
        | "rockstar launcher"
        | "rockstar games launcher"
        | "rockstar social club"
        | "social club"
        | "rgl" => Some("Rockstar Games Launcher"),
        "ubisoft" | "ubisoft connect" | "ubisoft+" | "ubisoft plus" | "uplay" => {
            Some("Ubisoft Connect")
        }
        "ea" | "ea app" | "ea play" | "eaapp" | "electronic arts" | "origin" => Some("EA App"),
        "xbox" | "xbox app" | "xbox game pass" | "xbox live" | "microsoft" | "microsoft store"
        | "ms store" | "windows store" => Some("Xbox"),
        "battle.net" | "battlenet" | "battle net" | "blizzard" | "blizzard battle.net" => {
            Some("Battle.net")
        }
        "wargaming" | "wargaming.net" | "wgc" => Some("Wargaming"),
        "riot" | "riot games" | "riot client" => Some("Riot Games"),
        "gog" | "gog.com" | "gog galaxy" => Some("GOG"),
        "standalone" => Some("Standalone"),
        _ => None,
    }
}

fn has_ascii_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || bytes.len() < nb.len() {
        return false;
    }
    let mut i = 0;
    while i + nb.len() <= bytes.len() {
        if &bytes[i..i + nb.len()] == nb {
            let left_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let right_ok =
                i + nb.len() == bytes.len() || !bytes[i + nb.len()].is_ascii_alphanumeric();
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn match_known_store_token(raw: &str) -> Option<&'static str> {
    if let Some(exact) = match_known_store_exact(raw) {
        return Some(exact);
    }
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    for (pat, canon) in [
        ("rockstar", "Rockstar Games Launcher"),
        ("social club", "Rockstar Games Launcher"),
        ("ubisoft", "Ubisoft Connect"),
        ("uplay", "Ubisoft Connect"),
        ("battle.net", "Battle.net"),
        ("battlenet", "Battle.net"),
        ("blizzard", "Battle.net"),
        ("wargaming", "Wargaming"),
        ("epicgames", "Epic Games"),
        ("epic games", "Epic Games"),
        ("epic", "Epic Games"),
        ("steam", "Steam"),
        ("ea-app", "EA App"),
        ("ea_app", "EA App"),
        ("eaapp", "EA App"),
        ("ea app", "EA App"),
        ("ea play", "EA App"),
        ("origin", "EA App"),
        ("microsoft store", "Xbox"),
        ("ms-store", "Xbox"),
        ("xbox", "Xbox"),
        ("riot", "Riot Games"),
        ("gog", "GOG"),
    ] {
        if has_ascii_word(&low, pat) {
            return Some(canon);
        }
    }
    None
}

pub fn canonical_store(raw: &str) -> String {
    let cleaned = plain(raw, 80);
    if cleaned.is_empty() {
        return String::new();
    }
    if let Some(c) = match_known_store_exact(&cleaned) {
        return c.to_owned();
    }
    let low = cleaned.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("//") {
        return match_known_store_token(&low).map(str::to_owned).unwrap_or_default();
    }
    if cleaned.bytes().all(|b| b.is_ascii_digit()) {
        return String::new();
    }
    cleaned
}

pub fn split_stores(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in raw.split([',', ';', '|']) {
        for piece in part.split(" / ") {
            let c = canonical_store(piece);
            if !c.is_empty() && !out.iter().any(|old| old.eq_ignore_ascii_case(&c)) {
                out.push(c);
            }
        }
    }
    out
}

fn push_unique_store(out: &mut Vec<String>, candidate: String) {
    if !candidate.is_empty() && !out.iter().any(|old| old.eq_ignore_ascii_case(&candidate)) {
        out.push(candidate);
    }
}

fn collect_explicit_stores(val: &JsonValue, out: &mut Vec<String>, depth: u8) {
    if depth > 2 || out.len() >= 12 {
        return;
    }
    if let Some(s) = val.as_str() {
        for item in split_stores(s) {
            push_unique_store(out, item);
        }
        return;
    }
    if val.is_array() {
        for item in val.members().take(16) {
            collect_explicit_stores(item, out, depth + 1);
        }
        return;
    }
    if val.is_object() {
        let mut found_here = false;
        for k in [
            "name",
            "title",
            "displayName",
            "label",
            "storeName",
            "platformName",
            "launcherName",
            "slug",
            "code",
            "key",
        ] {
            if let Some(s) = val[k].as_str() {
                let items = split_stores(s);
                if !items.is_empty() {
                    found_here = true;
                    for item in items {
                        push_unique_store(out, item);
                    }
                    break;
                }
            }
        }
        if !found_here {
            for k in ["icon", "logo", "image", "url"] {
                if let Some(s) = val[k].as_str() {
                    if let Some(known) = match_known_store_token(s) {
                        push_unique_store(out, known.to_owned());
                        break;
                    }
                }
            }
        }
    }
}

fn collect_hint_stores(val: &JsonValue, out: &mut Vec<String>, depth: u8) {
    if depth > 2 || out.len() >= 8 {
        return;
    }
    if let Some(s) = val.as_str() {
        if let Some(known) = match_known_store_token(s) {
            push_unique_store(out, known.to_owned());
        }
        return;
    }
    if val.is_array() {
        for item in val.members().take(16) {
            collect_hint_stores(item, out, depth + 1);
        }
        return;
    }
    if val.is_object() {
        for k in ["name", "title", "slug", "icon", "logo", "image", "url", "label"] {
            if !val[k].is_null() {
                collect_hint_stores(&val[k], out, depth + 1);
            }
        }
    }
}

fn stores_from_title_or_slug(title: &str, sources: &[&JsonValue], out: &mut Vec<String>) {
    // Check (...) and [...] groups in title strictly against known stores.
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut rest = title;
        while let Some(i) = rest.find(open) {
            let after = &rest[i + 1..];
            let Some(j) = after.find(close) else { break };
            let inner = &after[..j];
            if let Some(known) = match_known_store_exact(inner)
                .or_else(|| {
                    let low = inner.to_ascii_lowercase();
                    if low.contains("rockstar") {
                        Some("Rockstar Games Launcher")
                    } else {
                        match_known_store_token(inner)
                    }
                })
            {
                push_unique_store(out, known.to_owned());
            }
            rest = &after[j + 1..];
        }
    }
    // Check trailing " - <store>" or " | <store>".
    for sep in [" - ", " | "] {
        if let Some((_, tail)) = title.rsplit_once(sep) {
            if let Some(known) = match_known_store_exact(tail) {
                push_unique_store(out, known.to_owned());
            }
        }
    }
    if !out.is_empty() {
        return;
    }
    // Check slug tokens strictly with '-' or '_' delimiters.
    for obj in sources {
        if let Some(slug) = obj["slug"].as_str() {
            let low = slug.to_ascii_lowercase();
            for (tok, canon) in [
                ("rockstar", "Rockstar Games Launcher"),
                ("ubisoft", "Ubisoft Connect"),
                ("uplay", "Ubisoft Connect"),
                ("battlenet", "Battle.net"),
                ("battle-net", "Battle.net"),
                ("blizzard", "Battle.net"),
                ("wargaming", "Wargaming"),
                ("epic", "Epic Games"),
                ("steam", "Steam"),
                ("xbox", "Xbox"),
                ("origin", "EA App"),
                ("ea-app", "EA App"),
                ("ea_app", "EA App"),
                ("riot", "Riot Games"),
                ("gog", "GOG"),
            ] {
                if has_ascii_word(&low, tok) {
                    push_unique_store(out, canon.to_owned());
                }
            }
            if !out.is_empty() {
                break;
            }
        }
    }
}

fn extract_stores(sources: &[&JsonValue], title: &str) -> String {
    let mut out = Vec::new();
    // Tier 1: explicit store/platform/launcher/distribution/provider/drm/client keys.
    for obj in sources {
        for key in STORE_KEYS {
            if !obj[*key].is_null() {
                collect_explicit_stores(&obj[*key], &mut out, 0);
            }
        }
    }
    // Tier 2: icons/badges/tags/labels (known store tokens only).
    if out.is_empty() {
        for obj in sources {
            for key in STORE_HINT_KEYS {
                if !obj[*key].is_null() {
                    collect_hint_stores(&obj[*key], &mut out, 0);
                }
            }
        }
    }
    // Tier 3: title parenthetical/suffix or slug token fallback (known stores only).
    if out.is_empty() {
        stores_from_title_or_slug(title, sources, &mut out);
    }
    out.join(", ").chars().take(120).collect()
}

impl Game {
    pub fn stores(&self) -> Vec<String> {
        split_stores(&self.store)
    }
    pub fn parse(entry: &JsonValue) -> Self {
        let sources = [
            &entry["application"],
            &entry["app"],
            &entry["game"],
            &entry["item"],
            entry,
        ];
        let id = [
            &["appId", "applicationId", "application_id", "app_id"][..],
            &["id", "gameId"][..],
        ]
        .iter()
        .find_map(|keys| {
            sources.iter().find_map(|obj| {
                keys.iter().find_map(|key| {
                    let v = &obj[*key];
                    v.as_u64()
                        .or_else(|| v.as_str()?.parse().ok())
                        .filter(|id| *id > 0)
                })
            })
        });
        let field = |keys: &[&str], limit| {
            sources
                .iter()
                .find_map(|obj| {
                    keys.iter()
                        .map(|key| names(&obj[*key], limit))
                        .find(|v| !v.is_empty())
                })
                .unwrap_or_default()
        };
        let name = field(&["name", "title", "displayName"], 160);
        Self {
            id,
            #[cfg(any(windows, target_os = "macos"))]
            cover:sources.iter().find_map(|v| crate::covers::find(v)).unwrap_or_default(),
            store: extract_stores(&sources, &name),
            name,
            genre: field(&["genres", "genre", "categories"], 100),
            publisher: field(&["publisher", "publishers", "developer", "developers"], 90),
            description: field(
                &[
                    "description",
                    "shortDescription",
                    "short_description",
                    "summary",
                ],
                2600,
            ),
        }
    }
    pub(super) fn merge(&mut self, other: Self) {
        #[cfg(any(windows, target_os = "macos"))]
        if !other.cover.is_empty(){self.cover=other.cover;}
        if !other.name.is_empty() {
            self.name = other.name
        }
        if !other.store.is_empty() {
            self.store = other.store
        }
        if !other.publisher.is_empty() {
            self.publisher = other.publisher
        }
        if !other.genre.is_empty() {
            self.genre = other.genre
        }
        if !other.description.is_empty() {
            self.description = other.description
        }
    }
}
#[cfg(test)]
impl From<&str> for Game {
    fn from(s: &str) -> Self {
        Self {
            name: s.into(),
            ..Default::default()
        }
    }
}
#[cfg(test)]
impl PartialEq<&str> for Game {
    fn eq(&self, other: &&str) -> bool {
        self.name == *other
    }
}
pub struct Details {
    pub game: Game,
    pub waiting: bool,
    pub message: Option<&'static str>,
}
pub(super) fn fetch(
    id: u64,
    session: &mut Session,
    mut send: impl FnMut(&str, Option<&str>, Option<&Session>) -> Result<(u16, String)>,
) -> Result<Game> {
    let raw = get_json(
        session,
        &format!("/api/v1/boostore/applications/{id}"),
        &mut false,
        &mut send,
    )?;
    let root = json::parse(&raw).map_err(|_| INVALID)?;
    let game = Game::parse(unwrap(&root));
    if game.id.is_some_and(|v| v != id) || game == Game::default() {
        return Err(INVALID);
    }
    Ok(game)
}
impl Account {
    pub fn inspect(&mut self, index: usize) {
        let Some(game) = self.view(self.selected).games.get(index).cloned() else {
            return;
        };
        let waiting = game.id.is_some();
        self.details = Some(Details {
            game,
            waiting,
            message: if waiting {
                None
            } else {
                Some("Bu kayıtta Boosteroid oyun kimliği yok.")
            },
        });
    }
}
#[test]
fn game_identity_and_metadata() {
    let mut game = Game::parse(
        &json::parse(r#"{"id":400,"application":{"id":"73","name":"Game"},"store":{"name":"PC"}}"#)
            .unwrap(),
    );
    assert_eq!(game.id, Some(73));
    let mut s = Session::parse(r#"{"access_token":"unit"}"#, None).unwrap();
    game.merge(fetch(73,&mut s,|path,_,_|{
        assert_eq!(path,"/api/v1/boostore/applications/73");
        Ok((200,r#"{"data":{"id":73,"description":"<p>One &amp; two</p>","genres":[{"name":"Sport"}]}}"#.into()))
    }).unwrap());
    assert_eq!(game.description, "One & two");
    assert_eq!(game.store, "PC");
    assert_eq!(game.genre, "Sport");
    assert!(fetch(73, &mut s, |_, _, _| Ok((200, r#"{"id":99}"#.into()))).is_err());
}

#[test]
fn extracts_canonical_and_multi_stores_without_inventing() {
    let multi = Game::parse(
        &json::parse(
            r#"{"id":1,"name":"Red Dead Redemption 2","stores":[{"name":"steam"},{"name":"Rockstar"}]}"#,
        )
        .unwrap(),
    );
    assert_eq!(multi.store, "Steam, Rockstar Games Launcher");
    assert_eq!(multi.stores(), vec!["Steam", "Rockstar Games Launcher"]);

    let launcher = Game::parse(
        &json::parse(r#"{"id":2,"name":"FC 25","launcher":{"slug":"ea-app"}}"#).unwrap(),
    );
    assert_eq!(launcher.store, "EA App");

    let icon = Game::parse(
        &json::parse(
            r#"{"id":3,"name":"Fortnite","storeIcon":"https://cdn.example.com/icons/epic-games.svg"}"#,
        )
        .unwrap(),
    );
    assert_eq!(icon.store, "Epic Games");

    let title_fb = Game::parse(
        &json::parse(r#"{"id":4,"name":"Grand Theft Auto V (Rockstar)","genres":["Action"]}"#)
            .unwrap(),
    );
    assert_eq!(title_fb.store, "Rockstar Games Launcher");

    let none = Game::parse(
        &json::parse(r#"{"id":5,"name":"Mystery Game","genres":["RPG","Adventure"]}"#).unwrap(),
    );
    assert!(none.store.is_empty());
    assert!(none.stores().is_empty());

    let outer = Game::parse(
        &json::parse(r#"{"store":"uplay","application":{"id":6,"name":"Assassin"}}"#).unwrap(),
    );
    assert_eq!(outer.store, "Ubisoft Connect");
}

#[test]
fn card_selection_and_late_detail_reply() {
    use crate::{layout, Action, App, CONTENT, MY};
    let mut a = App::default();
    let user = Session::parse(r#"{"access_token":"unit"}"#, None).unwrap();
    a.account.session = Some(user.clone());
    let mut list = vec![Game::from("Other"); 8];
    list.extend(titles(r#"[{"id":22,"appId":51,"name":"Same"},{"id":24,"appId":52,"name":"Same"},{"title":"Missing"}]"#).unwrap());
    a.account.library = Some(list);
    a.go(MY);
    a.offset = 8;
    let b = layout(&mut a);
    a.act(b[CONTENT + 1].2);
    assert_eq!(a.account.details.as_ref().unwrap().game.id, Some(52));
    let b = layout(&mut a);
    assert!(matches!(b[a.focus].2, Action::Back));
    #[cfg(any(windows, target_os = "macos"))]
    {
        assert!(b.iter().any(|b| matches!(b.2, Action::CheckStream)));
        assert!(b.iter().any(|b| matches!(b.2, Action::Play)));
        a.act(Action::Play);
        assert_eq!(a.launch, Some(52));
    }
    a.act(Action::Back);
    assert_eq!((a.focus, a.offset), (CONTENT + 1, 8));
    a.act(Action::Info(8));
    let (tx, rx) = channel();
    a.account.pending = Some(rx);
    tx.send(Ok(Reply::Info(user, 52, Ok(Game::from("Too late")), false)))
        .unwrap();
    a.account.poll();
    assert_eq!(a.account.details.as_ref().unwrap().game.name, "Same");
    assert!(a.account.details.as_ref().unwrap().waiting);
    a.act(Action::Back);
    a.act(Action::Info(10));
    assert!(!a.account.details.as_ref().unwrap().waiting);
    #[cfg(any(windows, target_os = "macos"))]
    assert!(!layout(&mut a)
        .iter()
        .any(|b| matches!(b.2, Action::CheckStream)));
    a.go(crate::INSTALL);
    assert!(a.account.details.is_none());
}
