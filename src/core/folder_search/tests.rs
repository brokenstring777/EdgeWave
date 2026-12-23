use super::*;
use crate::core::model::{FolderKind, FolderSort};

fn folder(id: &str, name: &str, kind: FolderKind) -> FolderSpec {
    FolderSpec {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        path: kind_is_dir(id).then(|| format!(r"C:\{id}")),
        app_names: Vec::new(),
        max_items: 15,
        sort_by: FolderSort::Modified,
    }
}

fn kind_is_dir(id: &str) -> bool {
    matches!(id, "dir-xiazai" | "dir-vsdocs" | "dir-docs")
}

#[test]
fn empty_query_returns_no_folders() {
    let folders = vec![
        folder("dir-xiazai", "下载", FolderKind::Directory),
        folder("group-work", "工作分组", FolderKind::AppGroup),
    ];
    assert!(filter_folders(&folders, "").is_empty());
    assert!(filter_folders(&folders, "   \t ").is_empty());
}

#[test]
fn directory_and_app_group_match_chinese_full_pinyin_and_initials() {
    let folders = vec![
        folder("dir-xiazai", "下载", FolderKind::Directory),
        folder("group-work", "工作分组", FolderKind::AppGroup),
        folder("dir-vsdocs", "Visual Studio Docs", FolderKind::Directory),
        folder("group-game", "游戏", FolderKind::AppGroup),
    ];

    let by_chinese = filter_folders(&folders, "下载");
    assert_eq!(by_chinese.len(), 1);
    assert_eq!(by_chinese[0].id, "dir-xiazai");
    assert!(by_chinese[0].kind == FolderKind::Directory);

    let by_full_pinyin = filter_folders(&folders, "xiazai");
    assert_eq!(by_full_pinyin[0].id, "dir-xiazai");

    let by_initials = filter_folders(&folders, "xz");
    assert_eq!(by_initials[0].id, "dir-xiazai");

    // 虚拟分组（AppGroup）同样按名称命中：中文、全拼、首字母。
    assert_eq!(filter_folders(&folders, "工作")[0].id, "group-work");
    let group_full = filter_folders(&folders, "gongzuo");
    assert_eq!(group_full[0].id, "group-work");
    assert!(group_full[0].kind == FolderKind::AppGroup);
    assert_eq!(filter_folders(&folders, "gzfz")[0].id, "group-work");
    assert_eq!(filter_folders(&folders, "youxi")[0].id, "group-game");
    assert_eq!(filter_folders(&folders, "yx")[0].id, "group-game");
}

#[test]
fn multi_token_subsequence_and_relevance_ordering_work() {
    let folders = vec![
        folder("dir-docs", "Docs", FolderKind::Directory),
        folder("group-backup", "My Docs Backup", FolderKind::AppGroup),
        folder("dir-vsdocs", "Visual Studio Docs", FolderKind::Directory),
    ];
    // 精确匹配（tier 0）排在包含匹配之前；名称更短的优先。
    let docs = filter_folders(&folders, "docs");
    let ids: Vec<&str> = docs.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, vec!["dir-docs", "group-backup", "dir-vsdocs"]);

    // 多词跨词序命中。
    let multi = filter_folders(&folders, "studio visual");
    assert_eq!(multi.len(), 1);
    assert_eq!(multi[0].id, "dir-vsdocs");
    let multi2 = filter_folders(&folders, "visual docs");
    assert_eq!(multi2[0].id, "dir-vsdocs");

    // 子序列模糊命中。
    let sub = filter_folders(&folders, "vstd");
    assert_eq!(sub[0].id, "dir-vsdocs");

    // 不相关查询与跨文件夹拼接不误命中。
    assert!(filter_folders(&folders, "docs backup visual").is_empty());
}
