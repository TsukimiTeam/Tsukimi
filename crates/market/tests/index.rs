use tsukimi_market::{Category, coordinate, parse, repository};
use url::Url;

#[test]
fn marked_table_only_and_untrusted_links_remain_data() {
    let base = Url::parse("https://github.com/index-owner/list/blob/main/README.md").unwrap();
    for category in Category::ALL {
        let text = format!(
            "\u{feff}# Other\r\n\r\n| 名称 | 备注 |\n|---|---|\n| framework | ignored |\n\n<details><summary>plugins</summary>\n\n<!-- [GUOBA:{}:BEGIN] group -->\r\n<!-- instruction -->\n| 描述 | 源码 | 作者 | 名称 | unexpected |\n|---|---|---|---|---|\n| `hi` \\| [not a repo](https://github.com/other/unrelated) | [V2](https://github.com/owner/bot/blob/v2/%E6%9C%88.js) [V3](https://raw.githubusercontent.com/owner/bot/v3/%E6%9C%88.js) | [A](../../../../one) [B](https://gitee.com/two)| ~~[Bot](https://github.com/OWNER/Bot.git/)~~ | ignored |\n| missing | | | | |\n\n</details>\n\n## Tutorial\n| 名称 | 备注 |\n|---|---|\n| Deploy | skip |",
            category.marker
        );
        let result = parse(text.as_bytes(), category, &base).unwrap();
        assert_eq!(result.diagnostics.rows, 2);
        assert_eq!(result.diagnostics.malformed, 1);
        assert!(result.diagnostics.unknown_columns.contains("unexpected"));
        let item = &result.items[0];
        assert_eq!(item.authors.len(), 2);
        assert_eq!(item.authors[0].url, "https://github.com/one");
        assert!(item.discontinued);
        assert_eq!(item.description, "hi | not a repo");
        assert_eq!(
            item.coordinate.as_ref().unwrap().repository,
            "https://github.com/owner/bot"
        );
        assert_eq!(
            result.items.len(),
            if category.id == "javascript" { 2 } else { 1 }
        );
        if category.id == "javascript" {
            assert_eq!(
                item.coordinate.as_ref().unwrap().path.as_deref(),
                Some("月.js")
            );
            assert_ne!(item.id, result.items[1].id)
        }
    }
}

#[test]
fn format_changes_do_not_replace_a_snapshot() {
    let base = Url::parse("https://github.com/owner/repo/blob/main/README.md").unwrap();
    let category = Category::ALL[0];
    for text in [
        "<html>login</html>",
        "```\n<!-- [GUOBA:TOP:BEGIN] -->\n```\n| 名称 | 备注 |\n|---|---|\n| x | y |",
        "<!-- [GUOBA:TOP:BEGIN] -->\n| owner | title |\n|---|---|\n| a | b |",
        "<!-- [GUOBA:TOP:BEGIN] -->\n<!-- [GUOBA:TOP:END] -->\n| 名称 | 备注 |\n|---|---|\n| x | y |",
    ] {
        assert!(parse(text.as_bytes(), category, &base).is_err())
    }
}

#[test]
fn canonical_repos_are_not_names_or_guessed_mirrors() {
    assert_eq!(
        repository("git@github.com:ACME/Moon.git"),
        repository("https://github.com/acme/moon/")
    );
    assert_ne!(
        repository("https://gitee.com/acme/moon"),
        repository("https://github.com/acme/moon")
    );
    assert_ne!(
        repository("https://github.com/fork/moon"),
        repository("https://github.com/acme/moon")
    );
    assert!(coordinate("https://github.com/acme/moon/issues/22", false).is_none());
    assert!(coordinate("https://github.com/acme/moon/blob/main/%2F.js", true).is_none());
}
