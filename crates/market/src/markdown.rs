use crate::{Coordinate, coordinate, public_link, stable_id};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use url::Url;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: &'static str,
    pub file: &'static str,
    pub marker: &'static str,
}
impl Category {
    pub const ALL: [Self; 5] = [
        Self {
            id: "recommended",
            file: "README.md",
            marker: "TOP",
        },
        Self {
            id: "function",
            file: "Function-Plugin.md",
            marker: "FUNCTION_PLUGIN",
        },
        Self {
            id: "game",
            file: "Game-Plugin.md",
            marker: "GAME_PLUGIN",
        },
        Self {
            id: "wordGame",
            file: "WordGame-Plugin.md",
            marker: "WORD_GAME_PLUGIN",
        },
        Self {
            id: "javascript",
            file: "JS-Plugin.md",
            marker: "JS_PLUGIN",
        },
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub text: String,
    pub url: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<Link>,
    pub homepage: Option<String>,
    pub targets: Vec<Link>,
    pub coordinate: Option<Coordinate>,
    pub category: String,
    pub javascript: bool,
    pub discontinued: bool,
    #[serde(default)]
    pub metadata: Option<crate::registry::Metadata>,
}
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub file: String,
    pub rows: usize,
    pub parsed: usize,
    pub malformed: usize,
    pub unresolved: usize,
    pub unknown_columns: BTreeSet<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Document {
    pub diagnostics: Diagnostics,
    pub items: Vec<Item>,
}
#[derive(Default)]
struct Cell {
    text: String,
    links: Vec<Link>,
    struck: bool,
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH
}
fn column(text: &str) -> &'static str {
    match text.trim().to_ascii_lowercase().as_str() {
        "名称" | "插件名称" | "插件名" | "name" => "name",
        "作者" | "author" | "authors" => "author",
        "源码" | "source" => "source",
        "备注" | "说明" | "描述" | "description" => "description",
        "仓库" | "github" | "gitee" | "gitcode" | "repository" => "repository",
        _ => "unknown",
    }
}

pub fn parse(bytes: &[u8], category: Category, page_url: &Url) -> Result<Document, &'static str> {
    if bytes.len() > 1024 * 1024 {
        return Err("MARKET_DOCUMENT_LIMIT");
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "MARKET_DOCUMENT_ENCODING")?
        .trim_start_matches('\u{feff}');
    let marker = format!("[GUOBA:{}:BEGIN]", category.marker);
    let mut start = None;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        if !matches!(event, Event::Html(_)) {
            continue;
        }
        let mut offset = range.start;
        for line in text[range].split_inclusive('\n') {
            offset += line.len();
            if line
                .trim()
                .strip_prefix("<!--")
                .and_then(|inner| inner.strip_suffix("-->"))
                .and_then(|inner| inner.split_whitespace().next())
                == Some(&marker)
                && start.replace(offset).is_some()
            {
                return Err("MARKET_DUPLICATE_MARKER");
            }
        }
    }
    let start = start.ok_or("MARKET_MARKER_MISSING")?;
    let mut region = String::new();
    for line in text[start..].lines() {
        let plain = line.trim();
        if plain.starts_with('#') || plain.starts_with("<!-- [GUOBA:") {
            break;
        }
        if plain.starts_with("<!--") && plain.ends_with("-->")
            || plain.starts_with("<details")
            || plain.starts_with("<summary")
            || plain.starts_with("</details")
            || plain.starts_with("</summary")
        {
            continue;
        }
        region.push_str(line);
        region.push('\n');
    }
    let mut document = Document {
        diagnostics: Diagnostics {
            file: category.file.into(),
            ..Default::default()
        },
        items: Vec::new(),
    };
    let mut headers = Vec::new();
    let mut row = Vec::new();
    let mut cell: Option<Cell> = None;
    let mut link = None;
    let mut table = false;
    for event in Parser::new_ext(&region, options()) {
        match event {
            Event::Start(Tag::Table(_)) => table = true,
            Event::Start(Tag::TableCell) if table => cell = Some(Cell::default()),
            Event::Text(value) | Event::Code(value) if cell.is_some() => {
                cell.as_mut().unwrap().text.push_str(&value)
            }
            Event::SoftBreak | Event::HardBreak if cell.is_some() => {
                cell.as_mut().unwrap().text.push(' ')
            }
            Event::InlineHtml(value)
                if cell.is_some() && value.to_ascii_lowercase().starts_with("<br") =>
            {
                cell.as_mut().unwrap().text.push(' ')
            }
            Event::Start(Tag::Link { dest_url, .. }) if cell.is_some() => {
                link = public_link(&dest_url, page_url)
                    .map(|url| (cell.as_ref().unwrap().text.len(), url.to_string()))
            }
            Event::End(TagEnd::Link)
                if let (Some(current), Some((offset, url))) = (&mut cell, link.take()) =>
            {
                if current.links.len() < 24 {
                    current.links.push(Link {
                        text: current.text[offset..].trim().chars().take(160).collect(),
                        url,
                    })
                }
            }
            Event::Start(Tag::Strikethrough) if cell.is_some() => {
                cell.as_mut().unwrap().struck = true
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(value) = cell.take() {
                    row.push(value)
                }
            }
            Event::End(TagEnd::TableHead) => {
                headers = row
                    .drain(..)
                    .map(|value| {
                        let role = column(&value.text);
                        if role == "unknown" {
                            document
                                .diagnostics
                                .unknown_columns
                                .insert(value.text.chars().take(80).collect());
                        }
                        role
                    })
                    .collect();
                if headers.iter().filter(|role| **role == "name").count() != 1
                    || category.id == "javascript" && !headers.contains(&"source")
                {
                    return Err("MARKET_COLUMNS_CHANGED");
                }
            }
            Event::End(TagEnd::TableRow) => {
                document.diagnostics.rows += 1;
                if document.diagnostics.rows > 4000 {
                    return Err("MARKET_DOCUMENT_LIMIT");
                }
                collect_row(&headers, &row, category, page_url, &mut document);
                row.clear()
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    if document.items.is_empty() {
        return Err("MARKET_NO_VALID_ROWS");
    }
    Ok(document)
}

fn collect_row(headers: &[&str], row: &[Cell], category: Category, base: &Url, doc: &mut Document) {
    let get = |key| {
        headers
            .iter()
            .position(|role| *role == key)
            .and_then(|index| row.get(index))
    };
    let Some(name) =
        get("name").filter(|cell| !cell.text.trim().is_empty() && cell.text.len() < 1024)
    else {
        doc.diagnostics.malformed += 1;
        return;
    };
    let homepage = name.links.first().map(|link| link.url.clone());
    let description: String = get("description")
        .map(|cell| cell.text.trim().chars().take(2048).collect())
        .unwrap_or_default();
    let authors = get("author")
        .map(|cell| {
            let mut authors = cell.links.clone();
            if authors.is_empty() && !cell.text.trim().is_empty() {
                authors.push(Link {
                    text: cell.text.trim().chars().take(160).collect(),
                    url: String::new(),
                })
            }
            authors
        })
        .unwrap_or_default();
    let javascript = category.id == "javascript";
    let targets: Vec<_> = headers
        .iter()
        .zip(row)
        .filter(|(role, _)| {
            if javascript {
                **role == "source"
            } else {
                matches!(**role, "name" | "repository")
            }
        })
        .flat_map(|(_, cell)| cell.links.iter().cloned())
        .take(24)
        .collect();
    let mut coordinates: Vec<_> = targets
        .iter()
        .filter_map(|link| coordinate(&link.url, javascript))
        .collect();
    coordinates.sort_by_key(Coordinate::identity);
    coordinates.dedup();
    let choices: Vec<_> = if coordinates.is_empty() {
        doc.diagnostics.unresolved += 1;
        vec![None]
    } else {
        coordinates.into_iter().map(Some).collect()
    };
    doc.diagnostics.parsed += 1;
    for coordinate in choices {
        let identity = coordinate
            .as_ref()
            .map(Coordinate::identity)
            .unwrap_or_else(|| {
                format!(
                    "unresolved:{}:{}:{}",
                    base,
                    homepage.as_deref().unwrap_or(""),
                    serde_json::to_string(&targets).unwrap_or_default()
                )
            });
        let identity = if coordinate.is_none() && targets.is_empty() {
            format!("{identity}:row:{}", doc.diagnostics.rows)
        } else {
            identity
        };
        doc.items.push(Item {
            id: stable_id(&identity),
            name: name.text.trim().into(),
            description: description.clone(),
            authors: authors.clone(),
            homepage: homepage.clone(),
            targets: targets.clone(),
            coordinate,
            category: category.id.into(),
            javascript,
            discontinued: name.struck,
            metadata: None,
        });
    }
}
