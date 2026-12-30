pub(crate) mod config;
pub(crate) mod delete;
pub(crate) mod delete_window;
pub(crate) mod shell;
pub(crate) mod state;
pub(crate) mod window_spec;
pub(crate) mod windows;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Studio,
    Projects,
    LayerSplit,
    Canvas,
    History,
    Prompts,
}

impl Page {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Page::Studio => "工作台",
            Page::Projects => "项目",
            Page::LayerSplit => "智能分层",
            Page::Canvas => "无限画布",
            Page::History => "生成记录",
            Page::Prompts => "提示词库",
        }
    }
}
