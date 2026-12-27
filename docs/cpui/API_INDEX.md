# CPUI 0.2.0 API 速查索引（由源码自动生成）

> 本文件由 `scripts/sync_cpui_docs.py` 直接从 **项目实际锁定版本** 的 Rust 源码提取，
> 只包含当前版本真实存在的公开方法。编写代码前请先用本索引定位，再到对应源码文件阅读完整 rustdoc 示例。
> 不要凭记忆或参考 cpui.io 最新版（可能是更高版本）编造组件或参数。

- 锁定版本：`cpui = 0.2.0`，`cpui-icons = 0.2.0`
- 已收录 `ui.*` 组件/容器构造入口 67 个，`Ui` 其他通用方法 122 个。
- 查阅顺序：本索引定位方法与链式配置 → `zh-CN/<主题>.md` 读概念 → `src/ui/<组件>.rs` 读完整示例。

## 中文官方指南导航（离线可用）

| 主题 | 中文文档 | 英文对照 |
|---|---|---|
| 中文文档总目录 | [`zh-CN/README.md`](zh-CN/README.md) | [`README.md`](README.md) |
| 快速上手与界面编写规则 | [`zh-CN/guide.md`](zh-CN/guide.md) | [`guide.md`](guide.md) |
| 布局、尺寸、间距、滚动、层叠与页面结构 | [`zh-CN/layout.md`](zh-CN/layout.md) | [`layout.md`](layout.md) |
| 主题令牌、深色/浅色模式与自定义主题 | [`zh-CN/theming.md`](zh-CN/theming.md) | [`theming.md`](theming.md) |
| 国际化、多语言与 Fluent 翻译 | [`zh-CN/i18n.md`](zh-CN/i18n.md) | [`i18n.md`](i18n.md) |
| 自定义组件（函数、组合、Widget 构建器与自绘） | [`zh-CN/widgets.md`](zh-CN/widgets.md) | [`widgets.md`](widgets.md) |
| 系统通知（可选 cpui-notify crate） | [`zh-CN/notifications.md`](zh-CN/notifications.md) | [`notifications.md`](notifications.md) |
| 安装包分发与签名（macOS / Windows / Linux） | [`zh-CN/distribution.md`](zh-CN/distribution.md) | [`distribution.md`](distribution.md) |
| 设计理念与帧模型 | [`zh-CN/design.md`](zh-CN/design.md) | [`design.md`](design.md) |
| 性能预算与优化 | [`zh-CN/performance.md`](zh-CN/performance.md) | [`performance.md`](performance.md) |
| 版本策略与破坏性变更说明 | [`zh-CN/versioning.md`](zh-CN/versioning.md) | [`versioning.md`](versioning.md) |
| 路线图与平台支持 | [`zh-CN/roadmap.md`](zh-CN/roadmap.md) | [`roadmap.md`](roadmap.md) |
| 变更日志 | [`CHANGELOG.md`](CHANGELOG.md) | 同左 |

## 0. 核心心智模型（防错必读）

- **即时模式（Immediate Mode）**：界面是状态的函数。点击/变更结果在调用处立即返回：`if ui.button("保存").primary().clicked() { ... }`、`.changed()`、`.submitted()`。
- **容器与叶子组件分工**：
  - 容器 `Container`（`ui.row()`、`ui.column()`、`ui.card()`、`ui.scroll()`、`ui.grid()` 等）：负责 **内边距 `.p()` / `.px()`、子组件间距 `.gap()`、对齐 `.justify_*()` / `.items_*()`、背景圆角** 等，以 `.children(|ui| { ... })` 声明子组件。
  - 叶子组件 `Element<W>`（`ui.button()`、`ui.text()`、`ui.text_input()` 等）：负责自身外观（如 `.primary()`、`.outline()`、`.placeholder()`）与交互结果（`.clicked()`、`.changed()`）；**外边距** 用 `.m()` / `.mt()` 等，**需要内边距或背景时在外面套一层容器**。
- **关闭链**：无返回结果的展示组件直接 `;` 结束；`.clicked()`、`.changed()` 等会消费构建器并返回 `bool`。

## 目录

1. [组件与容器构造入口（`ui.*`）](#1-组件与容器构造入口ui)
2. [各构建器专有链式方法明细](#2-各构建器专有链式方法明细)
3. [Ui 通用方法（主题、窗口、输入、剪贴板、对话框控制、重绘等）](#3-ui-通用方法)
4. [Element / Container 通用交互结果、定位与外边距](#4-element--container-通用方法)
5. [Style 样式全集（容器及主题样式底层来源）](#5-style-样式全集)
6. [IconName 图标清单（按分类）](#6-iconname-图标清单按分类)

## 1. 组件与容器构造入口（`ui.*`）

> 按方法名排序。通用交互/外边距方法（第 4 节）适用于所有组件，不在各行重复列出。

| `ui` 构造方法 | 构建器类型 | 实现文件 | 专有链式方法 |
|---|---|---|---|
| `ui.accordion(&mut self) -> Accordion<'a>` | `Accordion` | [`src/ui/accordion.rs`](src/ui/accordion.rs) | `multiple`、`value`、`default_open`、`children` |
| `ui.add<W: Widget>(&mut self, widget: W) -> Element<'a, W>` | `Element` | [`src/ui.rs`](src/ui.rs) | 见第 4 节通用 Element 方法 |
| `ui.alert(&mut self, text: impl Display) -> Element<'a, Alert>` | `Alert` | [`src/ui/feedback.rs`](src/ui/feedback.rs) | `title`、`closable`、`closed` |
| `ui.alert_dialog(&mut self, key: impl Hash, title: impl Display) -> AlertDialog<'a>` | `AlertDialog` | [`src/ui/popup.rs`](src/ui/popup.rs) | `description`、`cancel`、`confirm`、`danger`、`confirmed` |
| `ui.avatar(&mut self, name: impl Display) -> Element<'a, Avatar<'u>>` | `Avatar` | [`src/ui/avatar.rs`](src/ui/avatar.rs) | `image`、`small`、`large`、`size` |
| `ui.avatar_group(&mut self) -> AvatarGroup<'a>` | `AvatarGroup` | [`src/ui/avatar.rs`](src/ui/avatar.rs) | `max`、`children` |
| `ui.button(&mut self, text: impl Display) -> Element<'a, Button>` | `Button` | [`src/ui/button.rs`](src/ui/button.rs) | `variant`、`primary`、`outline`、`ghost`、`danger`、`link`、`small`、`large`、`w`、`w_fill`、`icon`、`icon_end`、`icon_only`、`loading`、`action` |
| `ui.canvas(&mut self, width: impl Into<Sizing>, height: impl Into<Sizing>) -> Canvas<'a>` | `Canvas` | [`src/ui/canvas.rs`](src/ui/canvas.rs) | `focusable`、`keys`、`ime`、`aria_role`、`aria_label`、`aria_description`、`aria_value`、`aria_range`、`rounded`、`pointer_events_none`、`paint` |
| `ui.card(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.checkbox(&mut self, checked: &mut bool, text: impl Display) -> Element<'a, Checkbox<'u>>` | `Checkbox` | [`src/ui/checkbox.rs`](src/ui/checkbox.rs) | `indeterminate` |
| `ui.collapsible(&mut self, title: impl Display) -> Collapsible<'a>` | `Collapsible` | [`src/ui/collapsible.rs`](src/ui/collapsible.rs) | `open`、`default_open`、`children` |
| `ui.color_picker(&mut self, value: &mut Color) -> Element<'a, ColorPicker<'u>>` | `ColorPicker` | [`src/ui/color_picker.rs`](src/ui/color_picker.rs) | `alpha`、`presets` |
| `ui.column(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.combobox<V: PartialEq + Clone, T: Display>(&mut self, value: &mut V, options: &[(V, T)]) -> Element<'a, Combobox<V, T>>` | `Combobox` | [`src/ui/combobox.rs`](src/ui/combobox.rs) | `disabled_options`、`placeholder`、`w`、`w_fill`、`small`、`large` |
| `ui.container(&mut self, style: Style) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.context_menu(&mut self, target: &Response) -> ContextMenu<'a>` | `ContextMenu` | [`src/ui/popup.rs`](src/ui/popup.rs) | `children` |
| `ui.custom_area(&mut self, tag: u32, width: impl Into<Sizing>, height: impl Into<Sizing>) -> Element<'a, CustomArea>` | `CustomArea` | [`src/ui/canvas.rs`](src/ui/canvas.rs) | `opaque`、`revision`、`focusable`、`keys`、`ime`、`rounded`、`pointer_events_none` |
| `ui.dialog(&mut self, key: impl Hash) -> Dialog<'a>` | `Dialog` | [`src/ui/popup.rs`](src/ui/popup.rs) | `title`、`children` |
| `ui.drawer(&mut self, key: impl Hash) -> Drawer<'a>` | `Drawer` | [`src/ui/popup.rs`](src/ui/popup.rs) | `title`、`description`、`w`、`children` |
| `ui.drop_target<T: 'static>(&mut self, response: &Response) -> DropTarget<T>` | `DropTarget` | [`src/ui/drag.rs`](src/ui/drag.rs) | `hovered`、`payload`、`pointer_relative`、`drop` |
| `ui.dropdown_menu(&mut self, trigger: &Response) -> DropdownMenu<'a>` | `DropdownMenu` | [`src/ui/popup.rs`](src/ui/popup.rs) | `side`、`align`、`children` |
| `ui.empty(&mut self, title: impl Display) -> Empty<'a>` | `Empty` | [`src/ui/feedback.rs`](src/ui/feedback.rs) | `icon`、`description`、`children` |
| `ui.field(&mut self, label: impl Display) -> Field<'a>` | `Field` | [`src/ui/form.rs`](src/ui/form.rs) | `description`、`error`、`error_frame`、`required`、`when`、`when_some`、`children` |
| `ui.flow(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.form(&mut self) -> Form<'a>` | `Form` | [`src/ui/form.rs`](src/ui/form.rs) | `children` |
| `ui.grid(&mut self, column_min: impl Length) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.grid_cols(&mut self, columns: u32) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.heading(&mut self, text: impl Display) -> Element<'a, Text>` | `Text` | [`src/ui/text.rs`](src/ui/text.rs) | `text_size`、`text_sm`、`line_height`、`text_color`、`muted`、`font_weight`、`font_thin`、`font_extralight`、`font_light`、`font_normal`、`font_medium`、`font_semibold`、`font_bold`、`font_extrabold`、`font_black`、`italic` 等 25 个 |
| `ui.hover_card(&mut self, trigger: &Response) -> HoverCard<'a>` | `HoverCard` | [`src/ui/popup.rs`](src/ui/popup.rs) | `side`、`align`、`w`、`children` |
| `ui.icon(&mut self, name: IconName) -> Element<'a, Icon>` | `Icon` | [`src/ui/icon.rs`](src/ui/icon.rs) | `size`、`text_color` |
| `ui.image(&mut self, bitmap: &Bitmap) -> Element<'a, Image>` | `Image` | [`src/ui/image.rs`](src/ui/image.rs) | `alt`、`size`、`w`、`h` |
| `ui.list(&mut self, count: usize) -> List<'a>` | `List` | [`src/ui/list.rs`](src/ui/list.rs) | `row_height`、`estimated_row_height`、`w`、`h`、`h_fill`、`fill`、`bordered`、`rounded_md`、`style`、`stick_to_end`、`scrollbar`、`scrollbar_gutter`、`snap_start`、`snap_center`、`snap_end`、`show` 等 17 个 |
| `ui.menu(&mut self, title: impl Display) -> Menu<'a>` | `Menu` | [`src/ui/menu_bar.rs`](src/ui/menu_bar.rs) | `children` |
| `ui.menu_bar(&mut self) -> MenuBar<'a>` | `MenuBar` | [`src/ui/menu_bar.rs`](src/ui/menu_bar.rs) | `children` |
| `ui.menu_item(&mut self, text: impl Display) -> Element<'a, MenuItem>` | `MenuItem` | [`src/ui/menu.rs`](src/ui/menu.rs) | `icon`、`shortcut`、`action`、`description`、`checked`、`danger` |
| `ui.multi_combobox<V: PartialEq + Clone, T: Display>(… [参数较长，点源码链接查看])` | `Combobox` | [`src/ui/combobox.rs`](src/ui/combobox.rs) | `disabled_options`、`placeholder`、`w`、`w_fill`、`small`、`large` |
| `ui.multi_toggle_group<V: PartialEq>(&mut self, values: &mut Vec<V>) -> ToggleGroup<'a, V>` | `ToggleGroup` | [`src/ui/toggle_group.rs`](src/ui/toggle_group.rs) | `outline`、`small`、`large`、`aria_label`、`aria_description`、`children` |
| `ui.number_input<N: Num>(&mut self, value: &mut N, range: RangeInclusive<N>) -> Element<'a, NumberInput<N>>` | `NumberInput` | [`src/ui/number.rs`](src/ui/number.rs) | `step`、`decimals`、`steppers_start`、`steppers_end`、`steppers_around`、`small`、`large`、`w`、`w_fill` |
| `ui.overlay(&mut self, place: Place) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.popover(&mut self, trigger: &Response) -> Popover<'a>` | `Popover` | [`src/ui/popup.rs`](src/ui/popup.rs) | `side`、`align`、`w`、`children` |
| `ui.progress(&mut self, fraction: f64) -> Element<'a, Progress>` | `Progress` | [`src/ui/slider.rs`](src/ui/slider.rs) | `w`、`w_fill` |
| `ui.range_slider<N: Num>(&mut self, low: &mut N, high: &mut N, range: RangeInclusive<N>) -> Element<'a, RangeSlider<N>>` | `RangeSlider` | [`src/ui/slider.rs`](src/ui/slider.rs) | `step`、`w`、`w_fill` |
| `ui.reorderable<T, H: Hash, K: Fn(&T) -> H>(&mut self, items: &mut [T], key: K) -> Reorderable<'a, T, K>` | `H` | [`src/ui/reorderable.rs`](src/ui/reorderable.rs) | `row`、`gap`、`w_fill`、`show` |
| `ui.resizable(&mut self, size: &mut f32) -> Resizable<'a>` | `Resizable` | [`src/ui/resizable.rs`](src/ui/resizable.rs) | `vertical`、`size_second`、`min`、`max`、`min_rest`、`first` |
| `ui.rich_text<K>(&mut self, build: impl FnOnce(&mut RichTextUi<'a, K>)) -> Element<'a, RichText<K>>` | `RichText` | [`src/ui/rich_text.rs`](src/ui/rich_text.rs) | `text_size`、`text_sm`、`line_height`、`tabular_nums`、`text_color`、`muted`、`text_align`、`selectable`、`truncate`、`line_clamp`、`w`、`w_fill`、`clicked_key`、`middle_clicked_key`、`key_with_response` |
| `ui.row(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.scroll(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.segmented<V: PartialEq>(&mut self, value: &mut V) -> Segmented<'a, V>` | `Segmented` | [`src/ui/segmented.rs`](src/ui/segmented.rs) | `small`、`large`、`w_fill`、`aria_label`、`aria_description`、`children` |
| `ui.select<V: PartialEq + Clone, T: Display>(&mut self, value: &mut V, options: &[(V, T)]) -> Element<'a, Select<V, T>>` | `Select` | [`src/ui/select.rs`](src/ui/select.rs) | `disabled_options`、`w`、`small`、`large`、`w_fill` |
| `ui.sheet(&mut self, key: impl Hash) -> Sheet<'a>` | `Sheet` | [`src/ui/popup.rs`](src/ui/popup.rs) | `title`、`description`、`side`、`size`、`children` |
| `ui.sidebar_item<V: PartialEq>(&mut self, current: &mut V, value: V, text: impl Display) -> Element<'a, SidebarItem<V>>` | `SidebarItem` | [`src/ui/sidebar.rs`](src/ui/sidebar.rs) | `icon`、`badge` |
| `ui.skeleton(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.slider<N: Num>(&mut self, value: &mut N, range: RangeInclusive<N>) -> Element<'a, Slider<N>>` | `Slider` | [`src/ui/slider.rs`](src/ui/slider.rs) | `step`、`w`、`w_fill` |
| `ui.spinner(&mut self) -> Element<'a, Spinner>` | `Spinner` | [`src/ui/feedback.rs`](src/ui/feedback.rs) | `size` |
| `ui.stack(&mut self) -> Container<'a>` | `Container` | [`src/ui/container.rs`](src/ui/container.rs) | `children`、`w_fill`、`p`、`px`、`py`、`gap`、`justify_end`、`items_center`、`bg_muted`、`rounded_lg`、`border`、`style`、`rounded_sm`、`rounded_md`、`rounded_full`、`bordered`、`bg_surface`、`shadow_sm`、`shadow_md`、`shadow_lg` 等（共 115 个，见明细） |
| `ui.submenu(&mut self, text: impl Display) -> Submenu<'a>` | `Submenu` | [`src/ui/menu.rs`](src/ui/menu.rs) | `icon`、`description`、`disabled`、`children` |
| `ui.table(&mut self, columns: &[TableColumn<'u>], rows: usize) -> Table<'a>` | `Table` | [`src/ui/table.rs`](src/ui/table.rs) | `row_height`、`h`、`h_fill`、`scrollbar`、`scrollbar_gutter`、`snap_start`、`snap_center`、`snap_end`、`selected`、`selection`、`column_widths`、`sort`、`show` |
| `ui.tabs<V: PartialEq + Clone, T: Display>(&mut self, value: &mut V, tabs: &[(V, T)]) -> Element<'a, Tabs<V, T>>` | `Tabs` | [`src/ui/tabs.rs`](src/ui/tabs.rs) | `closable`、`disabled_tabs`、`line` |
| `ui.text(&mut self, text: impl Display) -> Element<'a, Text>` | `Text` | [`src/ui/text.rs`](src/ui/text.rs) | `text_size`、`text_sm`、`line_height`、`text_color`、`muted`、`font_weight`、`font_thin`、`font_extralight`、`font_light`、`font_normal`、`font_medium`、`font_semibold`、`font_bold`、`font_extrabold`、`font_black`、`italic` 等 25 个 |
| `ui.text_input(&mut self, value: &mut String) -> Element<'a, TextInput<'u>>` | `TextInput` | [`src/ui/text_input.rs`](src/ui/text_input.rs) | `placeholder`、`w`、`w_fill`、`small`、`large`、`multiline`、`max_rows`、`mono`、`no_wrap`、`autofocus`、`unframed`、`password`、`revealable`、`read_only`、`max_length`、`icon` 等 19 个 |
| `ui.textarea(&mut self, value: &mut String) -> Element<'a, TextInput<'u>>` | `TextInput` | [`src/ui/text_input.rs`](src/ui/text_input.rs) | `placeholder`、`w`、`w_fill`、`small`、`large`、`multiline`、`max_rows`、`mono`、`no_wrap`、`autofocus`、`unframed`、`password`、`revealable`、`read_only`、`max_length`、`icon` 等 19 个 |
| `ui.time_input(&mut self, value: &mut Option<Time>) -> Element<'a, TimeInput<'u>>` | `TimeInput` | [`src/ui/time_input.rs`](src/ui/time_input.rs) | `min`、`max`、`step`、`w`、`w_fill`、`small`、`large` |
| `ui.title(&mut self, text: impl Display) -> Element<'a, Text>` | `Text` | [`src/ui/text.rs`](src/ui/text.rs) | `text_size`、`text_sm`、`line_height`、`text_color`、`muted`、`font_weight`、`font_thin`、`font_extralight`、`font_light`、`font_normal`、`font_medium`、`font_semibold`、`font_bold`、`font_extrabold`、`font_black`、`italic` 等 25 个 |
| `ui.toast(&mut self, text: impl Display) -> Toast<'a>` | `Toast` | [`src/ui/toast.rs`](src/ui/toast.rs) | `description`、`tone`、`primary`、`success`、`warning`、`danger`、`icon`、`action`、`key`、`duration`、`persistent` |
| `ui.toggle(&mut self, pressed: &mut bool, text: impl Display) -> Element<'a, Toggle<'u>>` | `Toggle` | [`src/ui/toggle.rs`](src/ui/toggle.rs) | `outline`、`small`、`large`、`icon`、`icon_only` |
| `ui.toggle_group<V: PartialEq>(&mut self, value: &mut Option<V>) -> ToggleGroup<'a, V>` | `ToggleGroup` | [`src/ui/toggle_group.rs`](src/ui/toggle_group.rs) | `outline`、`small`、`large`、`aria_label`、`aria_description`、`children` |
| `ui.tree<T: PartialEq + Hash>(&mut self, selected: &mut Option<T>) -> Tree<'a, T>` | `Tree` | [`src/ui/tree.rs`](src/ui/tree.rs) | `selection`、`expanded`、`children` |

## 2. 各构建器专有链式方法明细

### `Accordion` — `src/ui/accordion.rs`

| 方法签名 | 说明 |
|---|---|
| `multiple(mut self) -> Self` | Lets several sections be open at once: each opens and closes on its own. |
| `value(mut self, value: &mut Option<usize>) -> Self` | Keeps which section is open in `value`, as its position from 0, or `None` for none: the application can read it and set it. Without this the framework keeps it. It has no effect when several sections may be open. |
| `default_open(mut self, index: usize) -> Self` | The section that is open the first time the accordion appears, as its position from 0. |
| `children<R>(self, f: impl FnOnce(&mut AccordionUi<'a>) -> R) -> R` | Places the accordion; `f` declares its sections with [`AccordionUi::item`]. Returns the result of `f`. |

### `Alert` — `src/ui/feedback.rs`

| 方法签名 | 说明 |
|---|---|
| `title(mut self, title: impl Display) -> Self` | A bold line above the text. |
| `closable(self) -> Self` | Adds a button that closes the alert. The application owns whether it shows: stop showing it once `closed` reports the button pressed. |
| `closed(self) -> bool` | Shows the alert and returns whether its `close button` was pressed. |

### `AlertDialog` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `description(mut self, text: impl Display) -> Self` | The text below the title. |
| `cancel(mut self, text: impl Display) -> Self` | The cancel button's text; by default `Locale::cancel` ("Cancel"). |
| `confirm(mut self, text: impl Display) -> Self` | The confirm button's text; by default `Locale::ok` ("OK"). |
| `danger(mut self) -> Self` | Marks the action as irreversible: danger color, and initial focus on the cancel button. |
| `confirmed(mut self) -> bool` | Shows the dialog while open and returns whether it was confirmed this frame. |

### `Avatar` — `src/ui/avatar.rs`

| 方法签名 | 说明 |
|---|---|
| `image(self, bitmap: &Bitmap) -> Self` | The picture, cropped to a circle around its middle. |
| `small(self) -> Self` | The small size, as high as a small control. |
| `large(self) -> Self` | The large size, as high as a large control. |
| `size(self, size: impl Length) -> Self` | The diameter, by default the height of a control. |

### `AvatarGroup` — `src/ui/avatar.rs`

| 方法签名 | 说明 |
|---|---|
| `max(mut self, max: usize) -> Self` | Shows at most `max` avatars, and counts the rest in one more, as "+3". |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Declares the avatars with `f`. Anything else declared there sits among them. |

### `Button` — `src/ui/button.rs`

| 方法签名 | 说明 |
|---|---|
| `variant(self, variant: ButtonVariant) -> Self` | The look. |
| `primary(self) -> Self` | The main action: accent background. |
| `outline(self) -> Self` | A transparent button with a border. |
| `ghost(self) -> Self` | No background until hovered. |
| `danger(self) -> Self` | A destructive action. |
| `link(self) -> Self` | Accent text without a background. |
| `small(self) -> Self` | The small size. |
| `large(self) -> Self` | The large size. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width. |
| `icon(self, icon: impl Into<IconSource>) -> Self` | Shows the icon `icon` before the text. |
| `icon_end(self, icon: impl Into<IconSource>) -> Self` | Shows the icon `icon` after the text. |
| `icon_only(self) -> Self` | Shows only the icon; the text stays the accessible name. Without an icon the text shows. |
| `loading(self, loading: bool) -> Self` | While `loading`, shows a spinner in place of the icon and ignores clicks. |
| `action<A: Action>(mut self, action: A) -> Self` | Triggers `action` on click; handle it in [`Ui::action`], together with the action's keys. |

### `Canvas` — `src/ui/canvas.rs`

| 方法签名 | 说明 |
|---|---|
| `focusable(mut self) -> Self` | Takes keyboard focus: it is a Tab stop, a press focuses it, and while focused from the keyboard it shows the theme's focus ring around its box. [`Response::focused`] tells whether it has focus. Disabled, it takes none. |
| `keys(mut self, keys: &[Key]) -> Self` | Keys the canvas handles while it has focus, read with [`Ui::key_pressed_on`]; the rest of the window, through [`Ui::key_pressed`], no longer sees them then. Also makes it `focusable`. |
| `ime(mut self) -> Self` | Takes text while it has focus: typed, pasted and composed with an input method, read with [`Ui::ime_on`] or, while drawing, [`Painter::ime`]. The canvas draws the text and the composition itself, and tells the input method where the caret is with [`Painter::ime_caret`], so the candidate window opens there. |
| `aria_role(mut self, role: accesskit::Role) -> Self` | What assistive technology is told the canvas is: a slider, a meter, a button. Without one, a canvas given a name or a value is an image. |
| `aria_label(mut self, text: impl Display) -> Self` | The name assistive technology reads. |
| `aria_description(mut self, text: impl Display) -> Self` | Tells assistive technology more than the name does, without drawing anything. |
| `aria_value(mut self, text: impl Display) -> Self` | The value assistive technology reads, as text: "3 of 5 stars". |
| `aria_range(mut self, value: f64, min: f64, max: f64) -> Self` | A numeric value between `min` and `max`, for a slider, meter or progress. Assistive technology steps a slider with the arrow keys, so take those with `keys`. |
| `rounded(mut self, radius: impl Length) -> Self` | The corner radius of the box, which its focus ring follows. |
| `pointer_events_none(mut self) -> Self` | Lets the pointer pass through to what is under the canvas, such as the row it is drawn in: presses and hover go there, and the canvas reports neither. For glyphs, meters and art drawn inside or behind clickable content. Keyboard focus is unchanged. |
| `paint(self, draw: impl FnOnce(&mut Painter<'_>)) -> Response` | Places the canvas and returns its interaction result. `draw` runs immediately and records drawing commands with a [`Painter`], which are drawn at the canvas's position after layout. |

### `Checkbox` — `src/ui/checkbox.rs`

| 方法签名 | 说明 |
|---|---|
| `indeterminate(self, indeterminate: bool) -> Self` | Shows a dash instead of the check mark while `indeterminate` is true. |

### `Collapsible` — `src/ui/collapsible.rs`

| 方法签名 | 说明 |
|---|---|
| `open(mut self, open: &mut bool) -> Self` | Keeps whether the section is expanded in `open` instead: the user's clicks change it, and so can the app, as to show a field with an error. |
| `default_open(mut self, open: bool) -> Self` | Whether the section starts expanded the first time it appears. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Places the section; `f` declares its content while expanded. Returns the result of `f`, or `None` while collapsed. The height follows the theme's motion when the section opens or closes, and `f` still runs until the closing transition has finished. |

### `ColorPicker` — `src/ui/color_picker.rs`

| 方法签名 | 说明 |
|---|---|
| `alpha(self) -> Self` | Adds a bar for the opacity, and shows it in the hex code as two more digits. |
| `presets(self, colors: &[Color]) -> Self` | Colors offered as swatches under the hex code; a click chooses one. |

### `Combobox` — `src/ui/combobox.rs`

| 方法签名 | 说明 |
|---|---|
| `disabled_options(mut self, values: &[V]) -> Self` | Disables the options of these values: they are dimmed, cannot be chosen, and the arrow keys pass over them. A multiple combobox keeps one the app has chosen: it cannot be removed. |
| `placeholder(mut self, text: impl Display) -> Self` | The text shown while nothing is chosen and nothing is typed. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. By default a combobox for one option is as wide as its longest option. |
| `w_fill(self) -> Self` | Takes the remaining width. |
| `small(self) -> Self` | The small size. |
| `large(self) -> Self` | The large size. |

### `Container` — `src/ui/container.rs`

| 方法签名 | 说明 |
|---|---|
| `style(mut self, style: Style) -> Self` | Replaces the whole style. Later methods adjust it. |
| `rounded_sm(self) -> Self` | The theme's `radius_sm`. |
| `rounded_md(self) -> Self` | The theme's control `radius`. |
| `rounded_lg(self) -> Self` | The theme's `radius_lg`. |
| `rounded_full(self) -> Self` | Fully rounded ends. |
| `bordered(self) -> Self` | A 1 logical pixel border in the theme's `border` color. |
| `bg_muted(self) -> Self` | Fills with the theme's `muted` color, for quiet areas. |
| `bg_surface(self) -> Self` | Fills with the theme's `surface` color, as cards and popups do. |
| `shadow_sm(self) -> Self` | A small theme-colored shadow. |
| `shadow_md(self) -> Self` | A medium theme-colored shadow, as on cards. |
| `shadow_lg(self) -> Self` | A large theme-colored shadow, as on popovers and dialogs. |
| `text_color(mut self, color: Color) -> Self` | The color of text and icons inside, unless they set their own. |
| `muted(self) -> Self` | Gives text and icons inside the `muted_foreground` color. |
| `text_sm(mut self) -> Self` | Gives text inside the theme's small font size. |
| `text_size(mut self, size: impl Length) -> Self` | The font size of text inside, in logical pixels. |
| `tabular_nums(mut self, tabular: bool) -> Self` | Whether the digits of text and rich text inside have one width, so that numbers line up in columns and keep their place as they change, as in a table. Fonts without tabular figures keep their digits. `false` keeps the font's own digits inside, where a container around gives them one width. |
| `line_height(mut self, height: impl Length) -> Self` | The height of each line of the text and rich text inside, in logical pixels. Headings, titles and the text of built-in widgets keep their own. |
| `disabled(mut self, disabled: bool) -> Self` | Disables every widget inside when true: dimmed, no pointer or keyboard, skipped by Tab. |
| `stick_to_end(mut self) -> Self` | Keeps a scroll area at its end while it is there: the bottom, or the right of a horizontal area. Content added at the end stays in view, as in a chat or a log, until the user scrolls away, and follows again once they scroll back. The area starts at its end. Other containers ignore it. |
| `both_axes(mut self) -> Self` | Makes a scroll area scroll down and across at once, for content larger than it both ways, such as a sheet or a diagram. Its content sizes it neither way, and a trackpad or finger moves it diagonally. `Ui::scroll_offset_x` reads how far it is scrolled across. Other containers ignore it. |
| `scrollbar(mut self, show: Scrollbar) -> Self` | Sets when the scrollbar of a scroll area shows: by default while the pointer is over the area and while it scrolls. Other containers ignore it. |
| `scrollbar_gutter(mut self) -> Self` | Keeps a strip of a scroll area for its scrollbar, so that the bar covers no content, and showing or hiding it moves nothing: for rows with buttons at their far edge. Other containers, and a `never shown` scrollbar, ignore it. |
| `snap_start(mut self) -> Self` | Brings a scroll area to rest with a child's start at its start: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. Other containers, and an area scrolling both ways, ignore it. |
| `snap_center(mut self) -> Self` | Brings a scroll area to rest with a child's center at its center: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. Other containers, and an area scrolling both ways, ignore it. |
| `snap_end(mut self) -> Self` | Brings a scroll area to rest with a child's end at its end: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. Other containers, and an area scrolling both ways, ignore it. |
| `drag_window(mut self) -> Self` | Makes the container work as a title bar: dragging its empty space moves the window, a double click there does what it does on the title bar, such as zoom or maximize, and a right click shows the `window menu`. The widgets inside keep their clicks. Disabled, it does neither; a scroll area or an overlay ignores it. |
| `when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self` | Applies `f` when `condition` is true. |
| `when_some<T>(self, value: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self` | Applies `f` to the value when there is one. |
| `hover(mut self, f: impl FnOnce(Style) -> Style) -> Self` | The look while the mouse pointer is over the container or a widget inside; a touch does not hover. `f` may change the background, border, radius, shadow, ring or opacity, eased over the theme's motion duration. Call it after the other style methods. Scroll areas and overlays ignore it. |
| `active(mut self, f: impl FnOnce(Style) -> Style) -> Self` | The look while the primary button is held on the container or a widget inside, on top of `hover`. |
| `focus_within(mut self, f: impl FnOnce(Style) -> Style) -> Self` | The look while a control inside has the keyboard focus. |
| `children<R>(mut self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Places the container with the children declared by `f`, and returns the result of `f`. |
| `children_with_response<R>(mut self, f: impl FnOnce(&mut Ui<'a>) -> R) -> (R, Response)` | Like `children`, also returning the container's interaction result. |
| `w(mut self, width: impl Into<Sizing>) -> Self` | 转发同名样式方法，示例 `.w(240)` |
| `h(mut self, height: impl Into<Sizing>) -> Self` | 转发同名样式方法，示例 `.h(48)` |
| `size(mut self, width: impl Into<Sizing>, height: impl Into<Sizing>) -> Self` | 转发同名样式方法，示例 `.size(240, 48)` |
| `w_fill(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill()` |
| `h_fill(mut self) -> Self` | 转发同名样式方法，示例 `.h_fill()` |
| `fill(mut self) -> Self` | 转发同名样式方法，示例 `.fill()` |
| `min_w(mut self, size: impl Length) -> Self` | 转发同名样式方法，示例 `.min_w(200)` |
| `max_w(mut self, size: impl Length) -> Self` | 转发同名样式方法，示例 `.max_w(320)` |
| `min_h(mut self, size: impl Length) -> Self` | 转发同名样式方法，示例 `.min_h(48)` |
| `max_h(mut self, size: impl Length) -> Self` | 转发同名样式方法，示例 `.max_h(240)` |
| `p(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.p(16)` |
| `px(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.px(16)` |
| `py(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.py(8)` |
| `pt(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.pt(8)` |
| `pr(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.pr(8)` |
| `pb(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.pb(8)` |
| `pl(mut self, padding: impl Length) -> Self` | 转发同名样式方法，示例 `.pl(8)` |
| `padding(mut self, padding: Edges) -> Self` | 转发同名样式方法，示例 `.padding(cpui::Edges::xy(16, 8))` |
| `gap(mut self, gap: impl Length) -> Self` | 转发同名样式方法，示例 `.gap(8)` |
| `justify_start(mut self) -> Self` | 转发同名样式方法，示例 `.justify_start()` |
| `justify_center(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill().justify_center()` |
| `justify_end(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill().justify_end()` |
| `justify_between(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill().justify_between()` |
| `justify_around(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill().justify_around()` |
| `justify_evenly(mut self) -> Self` | 转发同名样式方法，示例 `.w_fill().justify_evenly()` |
| `items_baseline(mut self) -> Self` | 转发同名样式方法，示例 `.items_baseline()` |
| `self_start(mut self) -> Self` | 转发同名样式方法，示例 `.self_start()` |
| `self_center(mut self) -> Self` | 转发同名样式方法，示例 `.self_center()` |
| `self_end(mut self) -> Self` | 转发同名样式方法，示例 `.self_end()` |
| `self_stretch(mut self) -> Self` | 转发同名样式方法，示例 `.self_stretch()` |
| `justify_self_start(mut self) -> Self` | 转发同名样式方法，示例 `.justify_self_start()` |
| `justify_self_center(mut self) -> Self` | 转发同名样式方法，示例 `.justify_self_center()` |
| `justify_self_end(mut self) -> Self` | 转发同名样式方法，示例 `.justify_self_end()` |
| `aspect_ratio(mut self, ratio: f32) -> Self` | 转发同名样式方法，示例 `.w(160).aspect_ratio(16.0 / 9.0)` |
| `gap_x(mut self, gap: impl Length) -> Self` | 转发同名样式方法，示例 `.flex_wrap().gap_x(6)` |
| `gap_y(mut self, gap: impl Length) -> Self` | 转发同名样式方法，示例 `.flex_wrap().gap_y(12)` |
| `layout_priority(mut self, priority: f32) -> Self` | 转发同名样式方法，示例 `.layout_priority(1.0)` |
| `col_span(mut self, columns: u32) -> Self` | 转发同名样式方法，示例 `.col_span(2)` |
| `offset(mut self, x: impl Length, y: impl Length) -> Self` | 转发同名样式方法，示例 `.offset(4, -4)` |
| `m(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.m(8)` |
| `mx(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mx(8)` |
| `my(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.my(8)` |
| `mt(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mt(8)` |
| `mr(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mr(8)` |
| `mb(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mb(8)` |
| `ml(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.ml(8)` |
| `margin(mut self, margin: Edges) -> Self` | 转发同名样式方法，示例 `.margin(cpui::Edges::xy(16, 8))` |
| `absolute(mut self) -> Self` | 转发同名样式方法，示例 `.absolute().top(0).right(0)` |
| `top(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().top(8)` |
| `right(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().right(8)` |
| `bottom(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().bottom(8)` |
| `left(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().left(8)` |
| `inset(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset(0)` |
| `inset_x(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_x(0).bottom(0)` |
| `inset_y(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_y(0).left(0)` |
| `items_start(mut self) -> Self` | 转发同名样式方法，示例 `.items_start()` |
| `items_center(mut self) -> Self` | 转发同名样式方法，示例 `.items_center()` |
| `items_end(mut self) -> Self` | 转发同名样式方法，示例 `.items_end()` |
| `items_stretch(mut self) -> Self` | 转发同名样式方法，示例 `.items_stretch()` |
| `center(mut self) -> Self` | 转发同名样式方法，示例 `.size(200, 80).center()` |
| `flex_row(mut self) -> Self` | 转发同名样式方法，示例 `.flex_row()` |
| `flex_col(mut self) -> Self` | 转发同名样式方法，示例 `.flex_col()` |
| `flex_wrap(mut self) -> Self` | 转发同名样式方法，示例 `.flex_wrap().gap(4)` |
| `bg(mut self, color: Color) -> Self` | 转发同名样式方法，示例 `.bg(cpui::Color::hex(0xf4f4f5))` |
| `bg_gradient(mut self, gradient: Gradient) -> Self` | 转发同名样式方法，示例 `.bg_gradient(cpui::Gradient::linear(90.0, cpui::Color::hex(0xf4f4f5), cpui::Color::hex(0xe4e4e7)))` |
| `rounded(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6)` |
| `rounded_t(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_t(0)` |
| `rounded_r(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_r(0)` |
| `rounded_b(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_b(0)` |
| `rounded_l(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_l(0)` |
| `rounded_tl(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_tl(0)` |
| `rounded_tr(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_tr(0)` |
| `rounded_br(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_br(0)` |
| `rounded_bl(mut self, radius: impl Length) -> Self` | 转发同名样式方法，示例 `.rounded(6).rounded_bl(0)` |
| `border(mut self, width: impl Length, color: Color) -> Self` | 转发同名样式方法，示例 `.border(1, cpui::Color::hex(0xe4e4e7))` |
| `border_dashed(mut self) -> Self` | 转发同名样式方法，示例 `.border(1, cpui::Color::hex(0xa1a1aa)).border_dashed()` |
| `border_dotted(mut self) -> Self` | 转发同名样式方法，示例 `.border(2, cpui::Color::hex(0xa1a1aa)).border_dotted()` |
| `border_solid(mut self) -> Self` | 转发同名样式方法，示例 `.border(1, cpui::Color::hex(0xe4e4e7)).border_dashed().border_solid()` |
| `overflow_hidden(mut self) -> Self` | 转发同名样式方法，示例 `.w(80).overflow_hidden()` |
| `shadow(mut self, blur: impl Length, offset: impl Length, color: Color) -> Self` | 转发同名样式方法，示例 `.shadow(12, 2, cpui::Color::hex(0x000000).alpha(0.1))` |
| `ring(mut self, width: impl Length, color: Color) -> Self` | 转发同名样式方法，示例 `.ring(3, cpui::Color::hex(0x2563eb).alpha(0.3))` |
| `opacity(mut self, opacity: f32) -> Self` | 转发同名样式方法，示例 `.opacity(0.5)` |

### `ContextMenu` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the items with `f` while open. |

### `CustomArea` — `src/ui/canvas.rs`

| 方法签名 | 说明 |
|---|---|
| `opaque(mut self) -> Self` | Declares that painting fills the whole area opaquely, so the background fill is skipped. |
| `revision(mut self, revision: u64) -> Self` | The content revision: the area is redrawn only when it or the area's position changes, or something else redraws part of it. Without one, it is redrawn every frame. |
| `focusable(mut self) -> Self` | Takes keyboard focus: it is a Tab stop, a press focuses it, and while focused from the keyboard it shows the theme's focus ring around its box. [`Response::focused`] tells whether it has focus. Disabled, it takes none. |
| `keys(mut self, keys: &[Key]) -> Self` | Keys the area handles while it has focus, read with [`Ui::key_pressed_on`]; the rest of the window, through [`Ui::key_pressed`], no longer sees them then. Also makes it `focusable`. |
| `ime(mut self) -> Self` | Takes text while it has focus: typed, pasted and composed with an input method, read with [`Ui::ime_on`]. The area draws the text and the composition itself, and tells the input method where the caret is with [`Ui::set_ime_caret`], so the candidate window opens there. |
| `rounded(mut self, radius: impl Length) -> Self` | The corner radius of the box, which its focus ring follows. |
| `pointer_events_none(mut self) -> Self` | Lets the pointer pass through to what is under the area, such as the row or title bar it is drawn in: presses and hover go there, and the area reports neither. For art drawn behind or inside clickable content. Keyboard focus is unchanged. |

### `Dialog` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `title(mut self, title: impl Display) -> Self` | The title, which also names the dialog for assistive technology. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the content with `f` while open. |

### `Drawer` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `title(mut self, title: impl Display) -> Self` | The title, which also names the drawer for screen readers. |
| `description(mut self, text: impl Display) -> Self` | A line under the title, in muted text. |
| `w(mut self, width: impl crate::style::Length) -> Self` | The width of the content, 480 by default; the drawer itself is as wide as the window, and the content is in the middle of it. A window narrower than this is filled. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the content with `f` while open: a column under the title. |

### `DropTarget` — `src/ui/drag.rs`

| 方法签名 | 说明 |
|---|---|
| `hovered(&self) -> bool` | Whether a drag carrying a `T` is over the target, such as to highlight it. |
| `payload(&self) -> Option<&T>` | The dragged value while a drag carrying a `T` is over the target. |
| `pointer_relative(&self) -> Option<(f32, f32)>` | Where the pointer is in the target while a drag carrying a `T` is over it, from 0 to 1 across and down, such as to drop before or after an item, or at an edge of a pane. |
| `drop(&mut self) -> Option<T>` | Takes the value dropped on the target this frame. Once taken, targets declared later, such as one around this one, get `None`. |

### `DropdownMenu` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `side(mut self, side: Side) -> Self` | The side of the trigger to appear on, below it by default. Without room there, it appears on the opposite side. |
| `align(mut self, align: Align) -> Self` | Where along that side: [`Align::Start`] lines it up with the start of the trigger, the default, [`Align::Center`] centers it on the trigger and [`Align::End`] lines up the ends. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the items with `f` while open. |

### `Element` — `src/ui.rs`

| 方法签名 | 说明 |
|---|---|
| `with(mut self, f: impl FnOnce(&mut W)) -> Self` | Changes the widget being declared. This is how a widget defined outside CPUI gets settings that chain like the built-in ones, through a trait on its element. |
| `disabled(mut self, disabled: bool) -> Self` | Disables the widget when `disabled` is true. |
| `tab_stop(mut self, tab_stop: bool) -> Self` | Sets whether Tab stops at the widget (`true` by default). One it passes over still takes focus when pressed or `focused by the app`, and Tab goes on from it to its neighbors. For the window buttons of a title bar of the app's own, which keyboard users reach through the window's shortcuts instead. |
| `maximize_button(mut self) -> Self` | Marks the widget as the window's maximize button, in a title bar of the app's own: on Windows 11, the pointer resting on it opens Snap Layouts, as on the system's button. It still takes its clicks, so maximize or restore the window when it is clicked. Ignored elsewhere. |
| `tooltip(mut self, text: impl Display) -> Self` | Shows `text` in a tooltip when the pointer rests on the widget, or while it has the keyboard focus. Escape closes it, before an open dialog, and so does activating the widget, until both the pointer and the focus have left it. |
| `aria_label(mut self, text: impl Display) -> Self` | Names the widget for assistive technology without drawing anything. |
| `aria_description(mut self, text: impl Display) -> Self` | Tells assistive technology more about the widget than its name does, such as what a setting changes, without drawing anything. It takes the place of the tooltip there, and the error of a `field` takes its place. |
| `aria_role(mut self, role: accesskit::Role) -> Self` | What assistive technology is told the widget is, for a widget drawn on a `canvas` or built from others. A canvas given a role, a name or a value is described as an image unless given another role. |
| `aria_value(mut self, text: impl Display) -> Self` | The value assistive technology reads, as text: "3 of 5 stars", "Monday 4 March". |
| `aria_range(mut self, value: f64, min: f64, max: f64) -> Self` | A numeric value between `min` and `max`, for sliders, meters and progress. Assistive technology steps it with the arrow keys, so handle those while focused. |
| `self_start(mut self) -> Self` | Aligns to the cross-axis start (top in a `stack`), overriding the container. |
| `self_center(mut self) -> Self` | Centers this widget on the cross axis (vertically in a stack). |
| `self_end(mut self) -> Self` | Aligns this widget to the end of the cross axis (the bottom in a stack). |
| `self_stretch(mut self) -> Self` | Stretches this widget on the cross axis if it has no fixed size there. |
| `layout_priority(mut self, priority: f32) -> Self` | Sets the priority for keeping width when a row is too narrow. |
| `col_span(mut self, columns: u32) -> Self` | Spans `columns` columns of the `grid`. |
| `offset(mut self, x: impl Length, y: impl Length) -> Self` | Draws this widget `x` right and `y` down of its layout position, moving nothing else. |
| `justify_self_start(mut self) -> Self` | In a `stack`, aligns to the left. |
| `justify_self_center(mut self) -> Self` | In a `stack`, centers horizontally. |
| `justify_self_end(mut self) -> Self` | In a `stack`, aligns to the right. |
| `when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self` | Applies `f` when `condition` is true. |
| `when_some<T>(self, value: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self` | Applies `f` to the value when there is one. |
| `response(mut self) -> Response` | Places the widget and returns its full interaction result. |
| `clicked(self) -> bool` | Places the widget and returns whether it was clicked this frame. |
| `clicks(self) -> u32` | Places the widget and returns how many clicks in a row this frame's click completes, or 0; see [`Response::clicks`]. |
| `double_clicked(self) -> bool` | Places the widget and returns whether it was double-clicked this frame. |
| `secondary_clicked(self) -> bool` | Places the widget and returns whether it got a secondary (right) button press this frame. |
| `middle_clicked(self) -> bool` | Places the widget and returns whether a middle-button click completed on it this frame. |
| `hovered(self) -> bool` | Places the widget and returns whether the mouse pointer is over it. A touch does not hover. |
| `lost_focus(self) -> bool` | Places the widget and returns [`Response::lost_focus`]. |
| `released(self) -> bool` | Places the widget and returns [`Response::released`]. |
| `changed(self) -> bool` | Places the widget and returns whether its value changed this frame. |
| `submitted(self) -> bool` | Places the widget and returns [`Response::submitted`]. |
| `m(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.m(8)` |
| `mx(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mx(8)` |
| `my(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.my(8)` |
| `mt(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mt(8)` |
| `mr(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mr(8)` |
| `mb(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mb(8)` |
| `ml(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.ml(8)` |
| `absolute(mut self) -> Self` | 转发同名样式方法，示例 `.absolute().top(0).right(0)` |
| `top(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().top(-4)` |
| `right(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().right(-4)` |
| `bottom(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().bottom(0)` |
| `left(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().left(0)` |
| `inset(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset(4)` |
| `inset_x(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_x(0).bottom(0)` |
| `inset_y(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_y(0).left(0)` |

### `Empty` — `src/ui/feedback.rs`

| 方法签名 | 说明 |
|---|---|
| `icon(mut self, icon: impl Into<IconSource>) -> Self` | A large muted icon above the title. |
| `description(mut self, text: impl Display) -> Self` | Small centered, wrapping text below the title. |
| `children<R>(mut self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Declares the empty state, with the actions declared by `f` below the description. |

### `Field` — `src/ui/form.rs`

| 方法签名 | 说明 |
|---|---|
| `description(mut self, text: impl Display) -> Self` | A note below the control. |
| `error(mut self, text: impl Display) -> Self` | An error in the danger color below the control, whose value is reported as invalid. Text inputs, selects, comboboxes and pickers in the field also take the danger color in their border and focus ring, unless `error_frame` turns that off. Pass it only while there is one, as with `when_some`. |
| `error_frame(mut self, on: bool) -> Self` | Whether an `error` also frames the control in the danger color; on by default. Off, only the message below the control shows the error. |
| `required(mut self) -> Self` | Adds an asterisk to the label and reports the control as required. The application still checks the value. |
| `when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self` | Applies `f` when `condition` is true. |
| `when_some<T>(self, value: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self` | Applies `f` to the value when there is one. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Places the field with the control declared by `f`, and returns the result of `f`. |

### `Form` — `src/ui/form.rs`

| 方法签名 | 说明 |
|---|---|
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Places the form with the fields declared by `f`, and returns the result of `f`. |

### `H` — `src/ui/reorderable.rs`

| 方法签名 | 说明 |
|---|---|
| `row(mut self) -> Self` | Lays the items out in a row, as tabs are, instead of a column. |
| `gap(mut self, gap: impl Length) -> Self` | The space between items. |
| `w_fill(mut self) -> Self` | Takes the available width. |
| `show(self, mut f: impl FnMut(&mut Ui<'_>, &mut T, &Response)) -> Option<(usize, usize)>` | Declares each item with `f`, in order, and returns the move made this frame, if any: the item that was at the first index is now at the second. |

### `HoverCard` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `side(mut self, side: Side) -> Self` | The side of the trigger to appear on, below it by default. Without room there, it appears on the opposite side. |
| `align(mut self, align: Align) -> Self` | Where along that side: [`Align::Start`] lines it up with the start of the trigger, the default, [`Align::Center`] centers it on the trigger and [`Align::End`] lines up the ends. |
| `w(mut self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. By default it is as wide as its content, so set one for text that wraps. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the content with `f` while open. |

### `Icon` — `src/ui/icon.rs`

| 方法签名 | 说明 |
|---|---|
| `size(self, size: impl Length) -> Self` | The side length in logical pixels. |
| `text_color(self, color: Color) -> Self` | The color. |

### `Image` — `src/ui/image.rs`

| 方法签名 | 说明 |
|---|---|
| `alt(mut self, text: impl fmt::Display) -> Self` | The accessible name. Without it the image is decorative and not announced. |
| `size(self, width: impl Into<Sizing>, height: impl Into<Sizing>) -> Self` | The width and height; a plain length is a fixed size. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `h(self, height: impl Into<Sizing>) -> Self` | The height; a plain length is a fixed height. |

### `List` — `src/ui/list.rs`

| 方法签名 | 说明 |
|---|---|
| `row_height(mut self, height: impl Length) -> Self` | The row height in logical pixels. The default is the theme's row height. Rows hold text, so the height grows with the window's text size as the theme's heights do. It replaces `estimated_row_height`: the last one set counts. |
| `estimated_row_height(mut self, height: impl Length) -> Self` | Lets each row be as tall as its content, with text that wraps, as in a chat or a feed. |
| `w(mut self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `h(mut self, height: impl Into<Sizing>) -> Self` | The height; a plain length is a fixed height. |
| `h_fill(mut self) -> Self` | Takes the remaining height. |
| `fill(mut self) -> Self` | Takes the remaining width and height. |
| `bordered(mut self) -> Self` | A 1 logical pixel border in the theme's `border` color. |
| `rounded_md(mut self) -> Self` | The theme's control `radius`. |
| `style(mut self, style: Style) -> Self` | Replaces the list's style with `style`. |
| `stick_to_end(mut self) -> Self` | Keeps the list at its last row while it is there. Rows added at the end stay in view, as in a chat or a log, until the user scrolls away, and follow again once they scroll back. |
| `scrollbar(mut self, show: Scrollbar) -> Self` | Sets when the list's scrollbar shows: by default while the pointer is over it and while it scrolls. |
| `scrollbar_gutter(mut self) -> Self` | Keeps a strip of the list for its scrollbar, so that the bar covers no row, and showing or hiding it moves nothing: for rows with buttons at their far edge. |
| `snap_start(mut self) -> Self` | Brings the list to rest with a row's start at its start: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `snap_center(mut self) -> Self` | Brings the list to rest with a row's center at its center: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `snap_end(mut self) -> Self` | Brings the list to rest with a row's end at its end: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `show(self, row: impl FnMut(&mut Ui<'a>, usize)) -> Response` | Places the list and returns its interaction result. `row` is called only for the visible rows, each keyed by its index; see `row_key` for rows that move. At any scroll position only one screen of rows is built, laid out and drawn. |
| `row_key<K: Hash>(self, key: impl Fn(usize) -> K) -> KeyedList<'a>` | Names each row by something that stays with it, such as a message's number, for rows that come and go. When rows are added or removed above the view, as when older messages load, the rows in view stay where they are, and what a row holds, such as keyboard focus, stays with that row. |

### `Menu` — `src/ui/menu_bar.rs`

| 方法签名 | 说明 |
|---|---|
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Places the title; `f` declares the items while open. Returns the result of `f`, or `None` while closed. Closing the bar, it fades out: `f` still runs for those frames to draw it, but nothing in it takes input. |

### `MenuBar` — `src/ui/menu_bar.rs`

| 方法签名 | 说明 |
|---|---|
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Places the menu bar with the menus declared by `f`, and returns the result of `f`. |

### `MenuItem` — `src/ui/menu.rs`

| 方法签名 | 说明 |
|---|---|
| `icon(self, icon: impl Into<IconSource>) -> Self` | Shows the icon `icon` before the text. |
| `shortcut(self, shortcut: Shortcut) -> Self` | Shows the keyboard shortcut of the same command at the end of the item. It does not handle the key; `action` shows the bound key and handles it as well. |
| `action<A: Action>(self, action: A) -> Self` | Triggers `action` when chosen, so [`Ui::action`] handles the item and the action's keys in one place. The item shows the action's first key and is disabled while the action is (see [`Ui::set_action_enabled`]). |
| `description(self, text: impl Display) -> Self` | A second, quieter line under the text, saying what the item does. |
| `checked(self, checked: bool) -> Self` | Makes the item one that is switched on and off, with a check at its end while `checked`. |
| `danger(self) -> Self` | A destructive command: the text and icon take the danger color. |

### `NumberInput` — `src/ui/number.rs`

| 方法签名 | 说明 |
|---|---|
| `step(self, step: N) -> Self` | The step of the arrow keys and buttons, by default 1. Non-positive steps are ignored. |
| `decimals(self, decimals: usize) -> Self` | Decimal places for floats, by default 0 with a whole step and 2 otherwise. |
| `steppers_start(self) -> Self` | Puts the − and + buttons before the field. They are after it by default. |
| `steppers_end(self) -> Self` | Puts the − and + buttons after the field. This is the default. |
| `steppers_around(self) -> Self` | Puts the − button before the field and the + button after it. |
| `small(self) -> Self` | The small size. |
| `large(self) -> Self` | The large size. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width. This is the default. |

### `Popover` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `side(mut self, side: Side) -> Self` | The side of the trigger to appear on, below it by default. Without room there, it appears on the opposite side. |
| `align(mut self, align: Align) -> Self` | Where along that side: [`Align::Start`] lines it up with the start of the trigger, the default, [`Align::Center`] centers it on the trigger and [`Align::End`] lines up the ends. |
| `w(mut self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. By default it is as wide as its content, so set one for content that fills the width, such as a form. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the content with `f` while open. |

### `Progress` — `src/ui/slider.rs`

| 方法签名 | 说明 |
|---|---|
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width (the default). |

### `RangeSlider` — `src/ui/slider.rs`

| 方法签名 | 说明 |
|---|---|
| `step(self, step: N) -> Self` | Snaps both values to multiples of `step` from the range's start, with reachable endpoints. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width (the default). |

### `Resizable` — `src/ui/resizable.rs`

| 方法签名 | 说明 |
|---|---|
| `vertical(mut self) -> Self` | Stacks the panes, first on top. `size` is then a height. |
| `size_second(mut self) -> Self` | Makes `size` the second pane's, with the first taking the rest, as for an inspector on the right or a terminal below. `min` and `max` are then the second pane's too. |
| `min(mut self, size: impl Length) -> Self` | The smallest size of the pane `size` is of. The other keeps at least the same, unless `min_rest` says otherwise. |
| `max(mut self, size: impl Length) -> Self` | The largest size of the pane `size` is of. |
| `min_rest(mut self, size: impl Length) -> Self` | The smallest size of the pane that takes the rest, where it differs from `min`: an editor beside a narrow sidebar, or a side holding a split of its own, which needs both its minimums and its divider, 5 logical pixels. |
| `first(self, f: impl FnOnce(&mut Ui<'a>)) -> ResizableSecond<'a>` | Declares the first pane, a clipping column, followed by the divider. |

### `RichText` — `src/ui/rich_text.rs`

| 方法签名 | 说明 |
|---|---|
| `text_size(self, size: impl Length) -> Self` | The font size of every run, in logical pixels. |
| `text_sm(self) -> Self` | The theme's small font size. |
| `line_height(self, height: impl Length) -> Self` | The height of each line in logical pixels, with the glyphs centered in it. One line is this tall, and wrapped text this many times its number of lines. |
| `tabular_nums(self, tabular: bool) -> Self` | Whether the digits of runs without a setting of their own have one width, so that numbers line up in columns and keep their place as they change. Fonts without tabular figures keep their digits. |
| `text_color(self, color: Color) -> Self` | The color of runs without their own. |
| `muted(self) -> Self` | The secondary text color (`Theme::muted_foreground`) for runs without their own. |
| `text_align(self, align: Align) -> Self` | The horizontal alignment of each line: start (default), center or end. |
| `selectable(self) -> Self` | Lets the user select across the runs and copy them as plain text. |
| `truncate(self) -> Self` | One line, shortened with an ellipsis when it does not fit. |
| `line_clamp(self, lines: u32) -> Self` | Wraps to at most `lines` lines, the last ending with an ellipsis when the paragraph goes on. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width. |
| `clicked_key(mut self) -> Option<K>` | Places the paragraph and returns the key of the link or tag clicked this frame, or activated with Enter or Space. |
| `middle_clicked_key(mut self) -> Option<K>` | Places the paragraph and returns the key of the link or tag clicked with the middle button this frame, such as one to open in a new tab. A middle click does not take focus. |
| `key_with_response(mut self) -> (Option<K>, Response)` | Places the paragraph and returns the key of the link or tag clicked, activated or middle-clicked this frame, with the paragraph's response. Its `clicked` tells a click or activation, which comes first, from a `middle click`. |

### `Segmented` — `src/ui/segmented.rs`

| 方法签名 | 说明 |
|---|---|
| `small(mut self) -> Self` | The small size. |
| `large(mut self) -> Self` | The large size. |
| `w_fill(mut self) -> Self` | Takes the available width and shares it equally among the segments. By default each is as wide as its content. |
| `aria_label(mut self, text: impl Display) -> Self` | Names the control for screen readers, as a form label would. |
| `aria_description(mut self, text: impl Display) -> Self` | Tells assistive technology more than the name does, without drawing anything. |
| `children(mut self, f: impl FnOnce(&mut SegmentedUi<'a, V>)) -> bool` | Declares the segments with `f`, and returns whether the choice changed this frame. |

### `Select` — `src/ui/select.rs`

| 方法签名 | 说明 |
|---|---|
| `disabled_options(mut self, values: &[V]) -> Self` | Disables the options of these values: they are dimmed, cannot be chosen, and the arrow keys pass over them. The app may still choose one of them. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `small(self) -> Self` | The theme's small control height and note font size. |
| `large(self) -> Self` | The theme's large control height. |
| `w_fill(self) -> Self` | Takes the remaining width. |

### `Sheet` — `src/ui/popup.rs`

| 方法签名 | 说明 |
|---|---|
| `title(mut self, title: impl Display) -> Self` | The title, which also names the sheet for assistive technology. |
| `description(mut self, text: impl Display) -> Self` | The text below the title. |
| `side(mut self, side: Side) -> Self` | The edge of the window the sheet is on and slides in from, the right one by default. |
| `size(mut self, size: impl crate::style::Length) -> Self` | How far the sheet reaches into the window: its width on the left or right, by default 384, and its height at the top or bottom, by default 320. Part of the window always stays uncovered. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Declares the content with `f` while open. |

### `SidebarItem` — `src/ui/sidebar.rs`

| 方法签名 | 说明 |
|---|---|
| `icon(self, icon: impl Into<IconSource>) -> Self` | An icon before the text. |
| `badge(mut self, text: impl Display) -> Self` | Text at the end of the row, such as an unread count. |

### `Slider` — `src/ui/slider.rs`

| 方法签名 | 说明 |
|---|---|
| `step(self, step: N) -> Self` | Snaps to multiples of `step` from the range's start. Both endpoints are reachable. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width (the default). |

### `Spinner` — `src/ui/feedback.rs`

| 方法签名 | 说明 |
|---|---|
| `size(self, size: impl crate::style::Length) -> Self` | The side length in logical pixels. |

### `Submenu` — `src/ui/menu.rs`

| 方法签名 | 说明 |
|---|---|
| `icon(mut self, icon: impl Into<IconSource>) -> Self` | Shows the icon `icon` before the text. |
| `description(mut self, text: impl Display) -> Self` | A second, quieter line under the text, saying what the submenu holds. |
| `disabled(mut self, disabled: bool) -> Self` | Disables the submenu when `disabled` is true, preventing it from opening. |
| `children<R>(self, f: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R>` | Places the submenu row; `f` declares its items while open. Returns the result of `f`, or `None` while closed. Closing with its menu, it fades out: `f` still runs for those frames to draw it, but nothing in it takes input. |

### `Table` — `src/ui/table.rs`

| 方法签名 | 说明 |
|---|---|
| `row_height(mut self, row_height: impl Length) -> Self` | The row height in logical pixels. Rows hold text, so the height grows with the window's text size as the theme's heights do. |
| `h(mut self, height: impl Into<Sizing>) -> Self` | The height including the header; a plain length is a fixed height. By default the table is as tall as its rows, up to 240 logical pixels, and scrolls beyond that. |
| `h_fill(self) -> Self` | Takes the remaining height. |
| `scrollbar(mut self, show: Scrollbar) -> Self` | Sets when the table's scrollbar shows: by default while the pointer is over it and while it scrolls. |
| `scrollbar_gutter(mut self) -> Self` | Keeps a strip of the table for its scrollbar, so that the bar covers no row, and showing or hiding it moves nothing: for rows with buttons at their far edge. |
| `snap_start(mut self) -> Self` | Brings the table to rest with a row's start at its start: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `snap_center(mut self) -> Self` | Brings the table to rest with a row's center at its center: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `snap_end(mut self) -> Self` | Brings the table to rest with a row's end at its end: once the user stops scrolling it, it glides to the nearest, as a carousel or a paged list does. Scrolling from code leaves it where it puts it. |
| `selected(mut self, row: &mut Option<usize>) -> Self` | Binds the selected row, which is highlighted. Without it the table keeps the row itself. |
| `selection(mut self, rows: &mut BTreeSet<usize>) -> Self` | Allows selecting several rows, bound to `rows`. |
| `column_widths(mut self, widths: &mut Vec<f32>) -> Self` | Binds the widths of `resizable` columns, to keep them. |
| `sort(mut self, sort: &mut Option<Sort>) -> Self` | Binds the sort; `None` means unsorted. |
| `show(self, mut row: impl FnMut(&mut TableRow<'a>, usize)) -> TableResponse` | Places the table. |

### `Tabs` — `src/ui/tabs.rs`

| 方法签名 | 说明 |
|---|---|
| `closable(self, closed: &mut Option<V>) -> Self` | Gives each tab a button that closes it, as the tabs of open files have. A click there, a middle click on the tab, or Delete while the tab bar has the keyboard (Backspace too on Apple platforms) writes the tab's value to `closed`. It stays until the app removes it, which it may do later, as after asking to save. Once the selected tab is gone, the one in its place is selected, in the next pass: look the value up without assuming it is there. A `disabled` tab has no button. |
| `disabled_tabs(mut self, values: &[V]) -> Self` | Disables the tabs of these values: they are dimmed, cannot be pressed, and the arrow keys pass over them. The app may still show one of them. |
| `line(self) -> Self` | The line variant, suited to page headers: no background, a line under the selected tab. |

### `Text` — `src/ui/text.rs`

| 方法签名 | 说明 |
|---|---|
| `text_size(self, size: impl Length) -> Self` | The font size in logical pixels, at a text scale of 1: it grows with the window's text size as the theme's sizes do (`Theme::text_size`). |
| `text_sm(self) -> Self` | The theme's small font size. |
| `line_height(self, height: impl Length) -> Self` | The height of each line in logical pixels, with the glyphs centered in it. One line is this tall, and wrapped text this many times its number of lines. |
| `text_color(self, color: Color) -> Self` | The text color. |
| `muted(self) -> Self` | The secondary text color (`Theme::muted_foreground`). |
| `font_weight(self, weight: FontWeight) -> Self` | The weight of the strokes, from the font's own weights; a font without a heavier one gets wider strokes. |
| `font_thin(self) -> Self` | Weight 100 ([`FontWeight::THIN`]). |
| `font_extralight(self) -> Self` | Weight 200 ([`FontWeight::EXTRA_LIGHT`]). |
| `font_light(self) -> Self` | Weight 300 ([`FontWeight::LIGHT`]). |
| `font_normal(self) -> Self` | Weight 400 ([`FontWeight::NORMAL`]). Text is regular unless told otherwise; this undoes a heavier weight. |
| `font_medium(self) -> Self` | Weight 500 ([`FontWeight::MEDIUM`]). |
| `font_semibold(self) -> Self` | Weight 600 ([`FontWeight::SEMIBOLD`]). |
| `font_bold(self) -> Self` | Weight 700 ([`FontWeight::BOLD`]). |
| `font_extrabold(self) -> Self` | Weight 800 ([`FontWeight::EXTRA_BOLD`]). |
| `font_black(self) -> Self` | Weight 900 ([`FontWeight::BLACK`]). |
| `italic(self) -> Self` | Italic. |
| `mono(self) -> Self` | Monospaced font; short for `.font(FontKind::Mono)`. |
| `font(self, font: FontKind) -> Self` | The font to draw with: a built-in kind, or a stack registered with `Options::fonts`. |
| `tabular_nums(self, tabular: bool) -> Self` | Whether digits have one width, so that numbers line up in columns and keep their place as they change, as in a timer or a table. Fonts without tabular figures keep their digits. |
| `text_align(self, align: Align) -> Self` | The horizontal alignment of each line: start (default), center or end. |
| `selectable(self) -> Self` | Lets the user select and copy the text. |
| `truncate(self) -> Self` | One line, shortened with an ellipsis when it does not fit. |
| `line_clamp(self, lines: u32) -> Self` | Wraps to at most `lines` lines, the last ending with an ellipsis when the text goes on. The text still narrows only to its longest word; for one line that may shrink to its ellipsis, |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width. |

### `TextInput` — `src/ui/text_input.rs`

| 方法签名 | 说明 |
|---|---|
| `placeholder(mut self, text: impl Display) -> Self` | Text shown while empty. |
| `w(self, width: impl Into<Sizing>) -> Self` | The width; a plain length is a fixed width. |
| `w_fill(self) -> Self` | Takes the remaining width (the default). |
| `small(self) -> Self` | The theme's small control height and note font size. |
| `large(self) -> Self` | The theme's large control height. |
| `multiline(self, rows: u32) -> Self` | Shows `rows` rows of wrapping text; Enter inserts a line break. |
| `max_rows(self, rows: u32) -> Self` | Lets a `multiline` input grow with its text, up to `rows` rows, before it scrolls, as the box for a message does. A single-line input ignores it. |
| `mono(self) -> Self` | Shows the text in the monospace font, as code, paths and logs are. |
| `no_wrap(self) -> Self` | Keeps each line of a `multiline` input whole and scrolls across to the ends of long ones, as an editor of code or logs does. A single-line input already does. |
| `autofocus(self) -> Self` | Takes the focus when first shown. |
| `unframed(self) -> Self` | Drops the frame, background and padding, for a box of the app's own that draws them around the input along with more, as a message composer's toolbar and status line. The input keeps its behavior and icons; give the box the focus ring with `focus_within`. |
| `password(self) -> Self` | Draws every character as a dot. |
| `revealable(self) -> Self` | Adds a button to a `password` input that shows what was typed, and hides it again. The input starts hidden. Ignored without `password`. |
| `read_only(self) -> Self` | Makes the text read-only. |
| `max_length(self, length: usize) -> Self` | Limits typing and pasting to `length` characters. |
| `icon(self, icon: impl Into<IconSource>) -> Self` | An icon before the text. A multiline input ignores it. |
| `icon_end(self, icon: impl Into<IconSource>) -> Self` | An icon after the text. A multiline input ignores it. |
| `clearable(self) -> Self` | Shows a clear button at the end while there is text. |
| `highlight(self, range: Range<usize>, color: Color) -> Self` | Paints `color` behind the bytes `range` of the value, as the matches of a search; call it once for each range. It stays where the bytes are this frame, so give it again from the value as it changes. [`Ui::select_text`] scrolls one into view. A password shows none. |

### `TimeInput` — `src/ui/time_input.rs`

| 方法签名 | 说明 |
|---|---|
| `min(self, time: Time) -> Self` | The earliest time: one typed or stepped before it becomes it. A range does not reach over midnight. |
| `max(self, time: Time) -> Self` | The latest time: one typed or stepped after it becomes it. |
| `step(self, minutes: u8) -> Self` | The minutes Up and Down go by, from the full hour. Any minute can still be typed. |
| `w(self, width: impl Into<Sizing>) -> Self` | The field's width, which is otherwise the segments'; the buttons stay beside it. |
| `w_fill(self) -> Self` | Fills the width available. |
| `small(self) -> Self` | The small size of controls. |
| `large(self) -> Self` | The large size of controls. |

### `Toast` — `src/ui/toast.rs`

| 方法签名 | 说明 |
|---|---|
| `description(mut self, text: impl Display) -> Self` | A second line in smaller muted text. |
| `tone(mut self, tone: Tone) -> Self` | Sets the tone: the icon's color, and the icon itself unless one is set. |
| `primary(self) -> Self` | The accent color. |
| `success(self) -> Self` | The success color. |
| `warning(self) -> Self` | The warning color. |
| `danger(self) -> Self` | The danger color. Screen readers announce the toast at once. |
| `icon(mut self, icon: impl Into<IconSource>) -> Self` | The icon before the text. |
| `action<A: Action>(mut self, label: impl Display, action: A) -> Self` | Adds a button, such as Undo, that triggers `action` and closes the toast. |
| `key(mut self, key: impl Hash) -> Self` | Identifies the toast by `key` instead of its text. |
| `duration(mut self, duration: Duration) -> Self` | How long the toast shows: 4 seconds by default, 8 with an action. |
| `persistent(mut self) -> Self` | Keeps the toast until its close button or [`Ui::close_toast`] closes it. |

### `Toggle` — `src/ui/toggle.rs`

| 方法签名 | 说明 |
|---|---|
| `outline(self) -> Self` | A border around it, for a toggle that stands alone. |
| `small(self) -> Self` | The small size. |
| `large(self) -> Self` | The large size. |
| `icon(self, icon: impl Into<IconSource>) -> Self` | The icon before the text. |
| `icon_only(self) -> Self` | Shows only the icon, in a square. The text still names the toggle to screen readers; add a `tooltip` for everyone else. |

### `ToggleGroup` — `src/ui/toggle_group.rs`

| 方法签名 | 说明 |
|---|---|
| `outline(mut self) -> Self` | A border around the group. |
| `small(mut self) -> Self` | The small size. |
| `large(mut self) -> Self` | The large size. |
| `aria_label(mut self, text: impl Display) -> Self` | Names the group for screen readers, as a form label would. |
| `aria_description(mut self, text: impl Display) -> Self` | Tells assistive technology more than the name does, without drawing anything. |
| `children(mut self, f: impl FnOnce(&mut ToggleGroupUi<'a, V>)) -> bool` | Declares the toggles with `f`, and returns whether one was pressed or released this frame. |

### `Tree` — `src/ui/tree.rs`

| 方法签名 | 说明 |
|---|---|
| `selection(mut self, items: &mut BTreeSet<T>) -> Self` | Allows selecting several items, bound to `items`. |
| `expanded(mut self, items: &mut BTreeSet<T>) -> Self` | Keeps which branches are expanded in `items`, by their values: the user's clicks and arrows change it, and so can the app, as to show a file in a tree of folders or to collapse them all. [`TreeItem::default_open`] is then without effect. |
| `children(self, f: impl FnOnce(&mut TreeUi<'a, T>))` | Places the tree; `f` declares its top-level items. |

## 3. Ui 通用方法

| 方法签名 | 说明 | 位置 |
|---|---|---|
| `action<A: Action>(&self, action: A) -> bool` | Returns whether `action` was triggered by a key, bound widget or [`Ui::trigger`]. | `src/action.rs` |
| `animate(&mut self, key: impl Hash, target: f32) -> f32` | Returns a value easing towards `target` (0–1) over the theme's motion duration, per `key`. | `src/ui.rs` |
| `animate_with(&mut self, key: impl Hash, target: f32, motion: Motion) -> f32` | Like [`Ui::animate`], with its own duration and curve. | `src/ui.rs` |
| `available_width(&mut self) -> f32` | Returns the content width of the current container, to choose a layout by available space. | `src/ui.rs` |
| `back_pressed(&self) -> bool` | Whether the Back button of a mouse or a keyboard was pressed, for going back in a history. | `src/ui.rs` |
| `badge(&mut self, text: impl Display) -> Element<'a, Badge>` | Short text in a pill, neutral by default. | `src/ui/feedback.rs` |
| `cancel_attention(&mut self)` | Stops asking for attention, as requested with [`Self::request_attention`]. Wayland ends a request only when the window is focused. | `src/window.rs` |
| `clear_badge(&mut self)` | Removes the badge shown with [`Self::set_badge`]. | `src/window.rs` |
| `clear_focus(&mut self)` | Takes the keyboard focus from the widget that has it, for an app that reads the keys and text itself with [`Self::input`], as for an editor drawn outside the widgets. | `src/ui.rs` |
| `clipboard_image(&self) -> Option<ClipboardImage>` | Reads the clipboard's image as PNG, such as a screenshot or an image copied in a browser; `None` if it holds none. An image `copied` earlier in this frame is returned, and text copied then leaves none. | `src/ui.rs` |
| `clipboard_text(&self) -> Option<String>` | Reads the clipboard's text (the X11 clipboard on Linux), `None` if it holds none. Text copied earlier in this frame is returned, though it is written only after the frame, and an image copied then leaves none. | `src/ui.rs` |
| `close_dialog(&mut self, key: impl Hash)` | Closes the dialog `key`. | `src/ui/popup.rs` |
| `close_popover(&mut self)` | Closes the popover being declared. | `src/ui/popup.rs` |
| `close_toast(&mut self, key: impl Hash)` | Closes the toast with the key `key`, which without [`Toast::key`] is its text. | `src/ui/toast.rs` |
| `close_window(&mut self)` | Closes this window after the frame without asking `App::close_requested`. After the last one, the app quits unless `App::update` keeps it running. The close button of a title bar of the app's own asks with [`Self::request_close`] instead. | `src/window.rs` |
| `copy_image(&mut self, image: ClipboardImage)` | Writes `image` to the clipboard after this frame, as PNG and in the form the system keeps images in, for pasting into other programs. Images are written on Windows, macOS, iOS and Linux (the X11 clipboard); Android and the web keep the clipboard as it is. | `src/ui.rs` |
| `copy_text(&mut self, text: impl Display)` | Writes `text` to the clipboard after this frame (the X11 clipboard on Linux). | `src/ui.rs` |
| `drag_outside_window(&self) -> bool` | Whether the pointer of a drag in progress is outside the window, such as to hint that dropping there opens a window. | `src/ui/drag.rs` |
| `drag_payload<T: 'static>(&self) -> Option<&T>` | The value being dragged, if it is a `T`. | `src/ui/drag.rs` |
| `drag_preview(&mut self, f: impl FnOnce(&mut Ui<'a>))` | Shows `f` in a panel beside the pointer while a drag is in progress inside the window. The panel looks like a popover's and lets the pointer through to the drop targets under it. | `src/ui/drag.rs` |
| `drag_source<T: 'static>(&mut self, response: &Response, payload: impl FnOnce() -> T) -> bool` | Makes the widget of `response` a drag source carrying a `T`, and returns whether it is being dragged. | `src/ui/drag.rs` |
| `drag_window(&mut self)` | Moves the window with the pointer while it is held down, as dragging a title bar does. Call it when a press on a drawn handle starts; for a container, use `Container::drag_window`. Mobile and the web ignore it. | `src/window.rs` |
| `dropped_files(&self) -> &[std::path::PathBuf]` | Returns the files dropped onto the window this frame. | `src/ui.rs` |
| `elapsed(&self) -> std::time::Duration` | Returns the time since the interface started, as of this frame. A clock for animations that also works in the browser, where `std::time::Instant` does not. | `src/ui.rs` |
| `file_dialog_outcome(&self, key: impl Hash) -> Option<FileDialogOutcome<'_>>` | Returns how the file dialog opened with `key` closed, in the frame it closes. | `src/file_dialog.rs` |
| `file_dialog_result(&self, key: impl Hash) -> Option<&[PathBuf]>` | Returns the paths chosen in the file dialog opened with `key`, in the frame it closes: one when saving or choosing one. `None` if nothing was chosen; see [`Ui::file_dialog_outcome`] to tell a cancel or a dialog the system could not show. | `src/file_dialog.rs` |
| `files_hovering(&self) -> bool` | Returns whether files are being dragged over the window, for a drop hint. | `src/ui.rs` |
| `focus(&mut self, response: &Response)` | Focuses the widget of `response` (this or the previous frame) and scrolls it into view. | `src/ui.rs` |
| `focus_window(&mut self)` | Brings this window to the front and gives it the keyboard after the frame, restoring it if it is minimized: for example when the user picks a notification about it. Call it once, when that happens. | `src/window.rs` |
| `font_system(&self) -> &FontSystem` | Returns the fonts the window draws with, to measure text, place carets and read font metrics during layout: the results equal those of the `Frame` that draws, so text laid out here can be drawn by [`Ui::custom_area`] or a canvas. The fonts are shared with CPUI, and [`FontSystem::revision`] changes when they do, so measurements can be kept until then. | `src/ui.rs` |
| `forward_pressed(&self) -> bool` | Whether the Forward button of a mouse or a keyboard was pressed, for going forward in a history. | `src/ui.rs` |
| `grab(&mut self, response: &Response)` | Makes the widget behind `response` handle touch drags instead of scrolling. | `src/ui.rs` |
| `hide_window(&mut self)` | Hides this window after the frame without closing it: it keeps its state, such as scroll positions and text being edited, and the windows `over it` hide with it. It stays open, so the app keeps running, as one in the tray or menu bar does. | `src/window.rs` |
| `ime_on(&self, response: &Response) -> Option<Ime<'_>>` | The text the canvas or custom area of `response` receives: typed, pasted and composed with an input method. `None` unless it takes text, with [`Canvas::ime`] or `custom_area`, and has focus. | `src/ui.rs` |
| `input(&self) -> &crate::input::Input` | This frame's input: the pointer, the keys pressed, whether Shift is held. | `src/ui.rs` |
| `is_dialog_open(&self, key: impl Hash) -> bool` | Whether the dialog `key` is open. | `src/ui/popup.rs` |
| `is_dragging(&self) -> bool` | Whether a drag is in progress. | `src/ui/drag.rs` |
| `is_scrolled_to_end(&self, area: &Response) -> bool` | Returns whether the scroll area or list of `area` shows the end of its content, or all of it, as of the last layout: for example to offer a way to the newest messages when the user has scrolled away from them. An area not laid out yet is at its end. | `src/ui/scroll.rs` |
| `is_window_open(&self, window: Window) -> bool` | Returns whether the window `window` is open. | `src/window.rs` |
| `kbd(&mut self, key: impl Display) -> Element<'a, Kbd>` | A key or shortcut drawn as a key cap. | `src/ui/feedback.rs` |
| `key<R>(&mut self, key: impl Hash, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Identifies the widgets in `f` by `key`. | `src/ui.rs` |
| `key_for<A: Action>(&self, action: A) -> Option<Shortcut>` | Returns the first key of `action` on this platform. | `src/action.rs` |
| `key_pressed(&self, key: Key) -> bool` | Returns whether `key` was pressed and not handled by the focused widget or an open popup. | `src/ui.rs` |
| `key_pressed_on(&self, response: &Response, key: Key) -> bool` | Returns whether `key` was pressed while the widget of `response` had focus. For a `canvas` that takes `keys`, and for any widget with keys it does not handle itself. | `src/ui.rs` |
| `keymap(&self) -> &Keymap` | Returns the keymap. | `src/action.rs` |
| `local<T: Clone + 'static>(&mut self, key: impl Hash, init: impl FnOnce() -> T) -> T` | Returns a copy of the state under `key`, created with `init` the first time. | `src/ui.rs` |
| `local_mut<T: 'static, R>(&mut self, key: impl Hash, init: impl FnOnce() -> T, f: impl FnOnce(&mut T) -> R) -> R` | Calls `f` with the state under `key`, created with `init` the first time. | `src/ui.rs` |
| `locale(&self) -> crate::Locale` | Returns the framework's own text (`Locale`). | `src/ui.rs` |
| `menu_label(&mut self, text: impl Display)` | A small heading over a group of menu items. | `src/ui/menu.rs` |
| `menu_separator(&mut self)` | A line between groups of menu items. | `src/ui/menu.rs` |
| `minimize_window(&mut self)` | Minimizes the window after the frame, as the minimize button of the system's title bar does. [`Self::focus_window`] brings it back. Ignored on the web and mobile, and for a window opened over another with [`Options::parent`], which minimizes with it. | `src/window.rs` |
| `monitors(&self) -> &[Monitor]` | Returns the screens, the main one among them, read when first asked for and again when screens are connected, removed or rearranged, or their work areas change. Empty where the system does not tell: on the web and mobile, and without a window. | `src/window.rs` |
| `open_dialog(&mut self, key: impl Hash)` | Opens the dialog `key`; [`Ui::dialog`] or [`Ui::alert_dialog`] shows it from the next pass. | `src/ui/popup.rs` |
| `open_window(&mut self, window: Window, options: Options)` | Opens `window` after this frame, or raises it if open, showing it if `hidden`. | `src/window.rs` |
| `pinch_on(&mut self, response: &Response) -> Option<crate::Pinch>` | The pinch zooming the widget of `response` this frame: two fingers moving apart or together over it on a touch screen or a macOS or Windows trackpad, or Command (Control outside Apple platforms) with the wheel, which then does not scroll. Linux reports no trackpad pinches to applications. Its center is from the widget's top left. | `src/ui.rs` |
| `pointer(&self) -> Option<(f32, f32)>` | Returns the pointer position in logical pixels. | `src/ui.rs` |
| `quit(&mut self)` | Closes all windows and returns from `run` or `run_in_background`. | `src/ui.rs` |
| `radio<V: PartialEq>(&mut self, current: &mut V, value: V, text: impl Display) -> Element<'a, Radio<V>>` | A radio button that sets `current` to `value` when clicked, selected while they are equal. | `src/ui/radio.rs` |
| `replace_text(&mut self, input: &Response, range: Range<usize>, text: &str)` | Replaces the bytes `range` of the text input of `input` with `text`, and puts the caret after it, as typing does: for a completion replacing what was typed, or a toolbar wrapping the selection. Each replacement is an undo step of its own, and does not focus the input. | `src/ui/text_input.rs` |
| `request_attention(&mut self, attention: Attention)` | Asks for the user's attention without taking focus, for example while waiting for their approval. See [`Attention`] for what each system shows. The request ends when the window is focused or with [`Self::cancel_attention`]. | `src/window.rs` |
| `request_close(&mut self)` | Closes this window after the frame as the close button of the system's title bar does: `App::close_requested` is asked first, for the windows `over it` and then this one, and either all close or none does. | `src/window.rs` |
| `request_repaint(&mut self)` | Keeps redrawing at the display's refresh rate after this frame. | `src/ui.rs` |
| `request_repaint_after(&mut self, delay: Duration)` | Draws a frame once `delay` has passed, and none before it unless something else changes: for a clock, a countdown, or a time such as "5 min ago". The earliest of a frame's requests wins. | `src/ui.rs` |
| `scale_factor(&self) -> f32` | Returns the display's scale: physical pixels per logical pixel, as [`Frame::scale`] gives while drawing. During layout it tells the size in pixels to prepare an image at, such as a diagram rendered in the background. It changes when the window moves to another display, which brings a new frame. | `src/ui.rs` |
| `scroll_into_view(&mut self, response: &Response)` | Scrolls the enclosing scroll areas just enough to show the widget of `response`, this or the previous frame's, without focusing it. | `src/ui.rs` |
| `scroll_metrics(&self, area: &Response) -> Option<ScrollMetrics>` | Returns how far the scroll area, list, table or text input of `area` is scrolled along its axis (down for an area scrolling `both ways`), how much of its content shows and how long the content is, as of the last layout; `None` before it is laid out. | `src/ui/scroll.rs` |
| `scroll_metrics_x(&self, area: &Response) -> Option<ScrollMetrics>` | Returns what [`Self::scroll_metrics`] does across, for a scroll area that scrolls `both ways`; `None` for another area. | `src/ui/scroll.rs` |
| `scroll_offset(&self, area: &Response) -> f32` | Returns how far the scroll area, list, table or text input of `area` is scrolled from its start, in logical pixels along its axis (down for an area scrolling `both ways`), as of the last layout; 0 for an area not laid out yet. Keep it to open the area at the same place the next time with [`Self::set_scroll_offset`]; for a list, [`Self::top_row`] keeps the place by its row. | `src/ui/scroll.rs` |
| `scroll_offset_x(&self, area: &Response) -> f32` | Returns how far a table, a multiline input whose lines are `not wrapped`, or a scroll area that scrolls `both ways`, is scrolled from its left, in logical pixels, as of the last layout; 0 for another area or one not laid out yet. [`Self::scroll_offset`] gives how far it is scrolled down. | `src/ui/scroll.rs` |
| `scroll_to_end(&mut self, area: &Response)` | Scrolls the scroll area or list of `area` to the end of its content, including content added this frame. Takes effect this frame. An area that sticks to its end follows again from there. | `src/ui/scroll.rs` |
| `scroll_to_row(&mut self, list: &Response, row: usize)` | Scrolls the list of `list`, the result of [`List::show`] this or the previous frame, just enough to show row `row`: to its top if the row is above, to its bottom if below, and to its top if it is taller than the view. | `src/ui/list.rs` |
| `select_text(&mut self, input: &Response, range: Range<usize>)` | Selects the bytes `range` of the text input of `input`, with the caret at its end; an empty range puts the caret there. It does not focus the input. | `src/ui/text_input.rs` |
| `separator(&mut self)` | Adds a full-width horizontal divider. | `src/ui.rs` |
| `set_action_enabled<A: Action>(&mut self, action: A, enabled: bool)` | Enables or disables `action`, including its keys and bound widgets. | `src/action.rs` |
| `set_always_on_top(&mut self, always_on_top: bool)` | Keeps the window above other windows, or stops doing so. Ignored on Wayland, the web and mobile. | `src/ui.rs` |
| `set_appearance(&mut self, appearance: Appearance)` | Sets light, dark or system appearance, effective immediately. | `src/ui.rs` |
| `set_badge(&mut self, text: impl Display)` | Shows `text`, such as a count of unread items, on the application's icon after the frame: in the Dock on macOS, and over each window's taskbar button on Windows, where it fits about two characters. The badge stays until changed or [`Self::clear_badge`]. Setting the same text again, as every frame may, costs nothing. Ignored on Linux, which has no common badge, on the web and on mobile. | `src/window.rs` |
| `set_click_through(&mut self, click_through: bool)` | Lets the pointer through the window to what is behind it, or stops doing so; see [`Options::click_through`]. A window the pointer goes through gets no clicks to turn this off with: do it from another window, a shortcut or a timer, through the state the windows share. Ignored on the web and mobile. | `src/window.rs` |
| `set_cursor(&mut self, cursor: CursorIcon)` | Sets the pointer shape. Call it every frame that needs it. | `src/ui.rs` |
| `set_fullscreen(&mut self, fullscreen: bool)` | Enters or leaves full screen. | `src/ui.rs` |
| `set_ime_caret(&mut self, response: &Response, rect: Rect)` | Tells the input method where the caret of the canvas or custom area of `response` is, in its own coordinates: the candidate window opens next to `rect` without covering it. | `src/ui.rs` |
| `set_keymap(&mut self, keymap: Keymap)` | Replaces the keymap in every window from the next frame. | `src/action.rs` |
| `set_language(&mut self, tag: &str) -> bool` | Switches the installed `translations` to the language that best matches `tag`, and the framework's own text with them, in every window. Returns whether a language matched. | `src/ui.rs` |
| `set_locale(&mut self, locale: crate::Locale)` | Sets the framework's own text in every window, effective immediately. | `src/ui.rs` |
| `set_scroll_offset(&mut self, area: &Response, offset: impl Length)` | Scrolls the scroll area, list, table or text input of `area` to `offset` logical pixels from its start along its axis (down for an area scrolling `both ways`), as far as its content allows. Takes effect this frame, and stops a fling. An area that sticks to its end follows again once scrolled back there. Asked every frame, as to keep two areas in step, it lets the window idle while nothing moves. | `src/ui/scroll.rs` |
| `set_scroll_offset_x(&mut self, area: &Response, offset: impl Length)` | Scrolls a table, or a scroll area that scrolls `both ways`, to `offset` logical pixels from its left, as far as its content allows, as [`Self::set_scroll_offset`] does down. Other areas ignore it. | `src/ui/scroll.rs` |
| `set_text_antialias(&mut self, antialias: TextAntialias)` | Sets how this window's text is antialiased, effective immediately. It follows the system until this is called. | `src/ui.rs` |
| `set_text_scale(&mut self, scale: TextScale)` | Sets the text size of every window, effective immediately: the system's, as by default, or a fixed scale. | `src/ui.rs` |
| `set_theme(&mut self, theme: Theme)` | Sets both light and dark themes to `theme`, effective immediately. | `src/ui.rs` |
| `set_themes(&mut self, light: Theme, dark: Theme)` | Sets the light and dark themes, effective immediately. | `src/ui.rs` |
| `set_title(&mut self, title: impl Display)` | Sets the window title. Setting the same title again, as every frame may, costs nothing. | `src/ui.rs` |
| `set_toast_insets(&mut self, insets: Edges)` | Keeps toasts clear of bars the app draws along the edges of the window: each of `insets` is how far one reaches in from its edge, such as the height of a title bar drawn with `Options::decorations` off. Toasts keep clear of the safe area and of an `integrated title bar` on their own. | `src/ui/toast.rs` |
| `set_toast_position(&mut self, position: ToastPosition)` | Sets where toasts show, for the ones showing and those to come. The bottom right by default. | `src/ui/toast.rs` |
| `set_top_row(&mut self, list: &Response, row: usize, offset: impl Length)` | Scrolls the list of `list`, the result of [`List::show`] this or the previous frame, so that row `row` is at its top with `offset` logical pixels of it above, as far as the content allows: to open it where the user left off, or to jump to a row. | `src/ui/list.rs` |
| `set_window_maximized(&mut self, maximized: bool)` | Maximizes the window after the frame, or with `false` restores it, as the maximize button of the system's title bar does. On macOS the window zooms to fill the screen apart from the menu bar and the Dock; full screen is [`Self::set_fullscreen`]. Ignored on the web and mobile. | `src/window.rs` |
| `set_window_position(&mut self, x: impl Length, y: impl Length)` | Moves the window after the frame, so that its top left corner is at (`x`, `y`) on the screen, in logical pixels. Ignored on Wayland, where a window cannot place itself, and on mobile. | `src/window.rs` |
| `set_window_size(&mut self, width: impl Length, height: impl Length)` | Resizes the window after the frame, so that its content is `width` × `height` logical pixels, within its minimum and maximum size. Ignored on mobile. | `src/window.rs` |
| `set_zoom(&mut self, zoom: f32)` | Sets the interface zoom factor (1.0 for none) in every window, effective immediately. | `src/ui.rs` |
| `shortcut_pressed(&self, shortcut: Shortcut) -> bool` | Returns whether `shortcut` was pressed and not handled by the focused widget or a popup. | `src/ui.rs` |
| `show_file_dialog(&mut self, key: impl Hash, mut dialog: FileDialog)` | Opens the file dialog `dialog` after this frame. | `src/file_dialog.rs` |
| `show_window_menu(&mut self, x: impl Length, y: impl Length)` | Shows the window's system menu after the frame, with its top left corner at (`x`, `y`) in the window, in logical pixels: restore, move, size, minimize, maximize and close, as the title bar's menu on Windows. A right click on the empty space of a `title bar` and Alt + Space show it already; call it for an app icon in a title bar of the app's own. Ignored elsewhere than on Windows. | `src/window.rs` |
| `sidebar_label(&mut self, text: impl Display)` | A small muted heading above a group of items. | `src/ui/sidebar.rs` |
| `spacer(&mut self)` | Adds space that takes the rest of the container. | `src/ui.rs` |
| `switch(&mut self, on: &mut bool, text: impl Display) -> Element<'a, Switch<'u>>` | A switch that toggles `on` when clicked, or with Space while focused. | `src/ui/switch.rs` |
| `take_dropped_outside<T: 'static>(&mut self) -> Option<T>` | Takes a `T` dropped outside the window this frame, such as a tab to open in a window of its own with [`Ui::open_window`]. | `src/ui/drag.rs` |
| `take_key(&mut self, key: Key) -> bool` | Returns whether `key` was pressed, and takes it, even from the focused widget: widgets declared after this call in the pass, and [`Self::key_pressed`], no longer see it. | `src/ui.rs` |
| `text_selection(&self, input: &Response) -> Option<TextSelection>` | Returns the caret and selection of the text input of `input`, as it left them this pass or the last; `None` for another widget or one not built yet. | `src/ui/text_input.rs` |
| `theme(&self) -> Theme` | Returns the current theme, scoped within [`Ui::with_theme`]. Read it before a setting chain, which borrows `ui`. Its sizes include the window's text size (`TextScale`), so a custom control sized from them matches the built-in ones. | `src/ui.rs` |
| `title_bar_insets(&self) -> TitleBarInsets` | Where the window buttons of an `integrated title bar` are. | `src/window.rs` |
| `tooltip(&mut self, response: &Response, text: impl Display)` | Shows the tooltip `text` once the pointer rests on the widget of `response`, as [`Element::tooltip`] does. Use it when the text depends on where the pointer is, such as the value under it in a chart. | `src/ui.rs` |
| `top_row(&self, list: &Response) -> (usize, f32)` | Returns the row at the top of the list of `list`, the result of [`List::show`], and how far that row is scrolled up out of view in logical pixels, as of the last layout; `(0, 0.0)` for an empty list or one not laid out yet. | `src/ui/list.rs` |
| `trigger<A: Action>(&mut self, action: A)` | Triggers `action`. [`Ui::action`] reports it in the next build pass, within the same frame. | `src/action.rs` |
| `vertical_separator(&mut self)` | A line down a row, as tall as the row, between groups of buttons in a toolbar. | `src/ui.rs` |
| `waker(&self) -> Waker` | Returns a handle for requesting redraws from other threads with [`Waker::wake`]. | `src/ui.rs` |
| `window(&self) -> Window` | Returns the window being built. | `src/window.rs` |
| `window_focused(&self) -> bool` | Returns whether this window has the keyboard, that is, whether it is the active window. A title bar of the app's own can dim when it is not, as the system's does. | `src/window.rs` |
| `window_maximized(&self) -> bool` | Returns whether the window is maximized, or on macOS zoomed, so that a title bar of the app's own shows its maximize button as a restore button. Always `false` on the web and mobile. | `src/window.rs` |
| `window_monitor(&self) -> Option<Monitor>` | Returns the screen the window is on, the one with most of it. `None` where `monitors` is empty. | `src/window.rs` |
| `window_position(&self) -> Option<(f32, f32)>` | Returns where the window is on the screen: its top left corner, with the title bar, in logical pixels, as [`Options::position`] takes it. Keep it to open the window at the same place the next time. `None` where the system does not tell: on Wayland, the web and mobile. | `src/window.rs` |
| `window_size(&self) -> (f32, f32)` | Returns the window content size in logical pixels. | `src/ui.rs` |
| `with_theme<R>(&mut self, theme: Theme, f: impl FnOnce(&mut Ui<'a>) -> R) -> R` | Builds and paints what `f` adds with `theme`, while the rest of the window keeps the app's theme, which does not change. Derived from [`Ui::theme`], it follows appearance changes and theme transitions. | `src/ui.rs` |
| `zoom(&self) -> f32` | Returns the interface zoom factor (1.0 for none). | `src/ui.rs` |

## 4. Element / Container 通用方法

### Response（事件结果，定义于 `src/ui/widget.rs`）

| 方法签名 | 说明 |
|---|---|
| `id(&self) -> Id` | The widget's id. |
| `rect(&self) -> Rect` | The widget's rectangle from last frame's layout, empty in the first frame. |
| `focused(&self) -> bool` | The widget, or a part of it, as the input of a combobox, has keyboard focus. |
| `focus_ring(&self) -> f32` | How strongly a `focusable canvas` shows its focus ring, from 0 to 1: above 0 only while it has focus from the keyboard, fading in. Built-in widgets draw their own ring and report 0. For a ring inside the drawing, or with `Style::focus_ring` on a box around it. |
| `hovered(&self) -> bool` | The mouse pointer is over the widget. A touch does not hover; see `pressed`. |
| `lost_focus(&self) -> bool` | The keyboard has left the widget this frame, by Tab, a press elsewhere or the app: the moment to check or keep what was typed. Moving between the parts of a built-in widget, into its own popup, as the calendar of a date picker, or into its edit menu does not count. |
| `released(&self) -> bool` | A press on the widget has ended this frame, wherever the pointer was by then, or was cancelled: the end of a drag, as of a `slider`, whose `changed` is true all the way. |
| `pressed(&self) -> bool` | The primary button is held after a press on the widget, or a finger rests on it without scrolling or tapped it a moment ago. |
| `clicked(&self) -> bool` | A click completed this frame. |
| `clicks(&self) -> u32` | How many clicks in a row this frame's click completes: 1 for a single click, 2 for a double click, 3 for a triple click and so on, or 0 without a click. |
| `double_clicked(&self) -> bool` | This frame's click is a double click. |
| `secondary_clicked(&self) -> bool` | The secondary (right) button was pressed on the widget this frame. |
| `middle_clicked(&self) -> bool` | A middle-button click completed on the widget this frame, such as one that closes a tab. |
| `changed(&self) -> bool` | The widget's value changed this frame. |
| `submitted(&self) -> bool` | Enter was pressed in a single-line text input. |
| `pasted(&self) -> bool` | The user pasted into the text input this frame, with the keyboard or the touch menu, whether or not the clipboard held text. Read an image it held with `Ui::clipboard_image`. |
| `closed(&self) -> bool` | Whether the `close button` of an alert was pressed, which is not a `click` on the alert. |
| `mark_changed(&mut self)` | Marks the value as changed. For custom widgets. |

### Element 通用方法（适用于所有 `ui.button()`、`ui.text()` 等叶子组件，含 placed! 外边距与定位）

| 方法签名 | 说明 |
|---|---|
| `with(mut self, f: impl FnOnce(&mut W)) -> Self` | Changes the widget being declared. This is how a widget defined outside CPUI gets settings that chain like the built-in ones, through a trait on its element. |
| `disabled(mut self, disabled: bool) -> Self` | Disables the widget when `disabled` is true. |
| `tab_stop(mut self, tab_stop: bool) -> Self` | Sets whether Tab stops at the widget (`true` by default). One it passes over still takes focus when pressed or `focused by the app`, and Tab goes on from it to its neighbors. For the window buttons of a title bar of the app's own, which keyboard users reach through the window's shortcuts instead. |
| `maximize_button(mut self) -> Self` | Marks the widget as the window's maximize button, in a title bar of the app's own: on Windows 11, the pointer resting on it opens Snap Layouts, as on the system's button. It still takes its clicks, so maximize or restore the window when it is clicked. Ignored elsewhere. |
| `tooltip(mut self, text: impl Display) -> Self` | Shows `text` in a tooltip when the pointer rests on the widget, or while it has the keyboard focus. Escape closes it, before an open dialog, and so does activating the widget, until both the pointer and the focus have left it. |
| `aria_label(mut self, text: impl Display) -> Self` | Names the widget for assistive technology without drawing anything. |
| `aria_description(mut self, text: impl Display) -> Self` | Tells assistive technology more about the widget than its name does, such as what a setting changes, without drawing anything. It takes the place of the tooltip there, and the error of a `field` takes its place. |
| `aria_role(mut self, role: accesskit::Role) -> Self` | What assistive technology is told the widget is, for a widget drawn on a `canvas` or built from others. A canvas given a role, a name or a value is described as an image unless given another role. |
| `aria_value(mut self, text: impl Display) -> Self` | The value assistive technology reads, as text: "3 of 5 stars", "Monday 4 March". |
| `aria_range(mut self, value: f64, min: f64, max: f64) -> Self` | A numeric value between `min` and `max`, for sliders, meters and progress. Assistive technology steps it with the arrow keys, so handle those while focused. |
| `self_start(mut self) -> Self` | Aligns to the cross-axis start (top in a `stack`), overriding the container. |
| `self_center(mut self) -> Self` | Centers this widget on the cross axis (vertically in a stack). |
| `self_end(mut self) -> Self` | Aligns this widget to the end of the cross axis (the bottom in a stack). |
| `self_stretch(mut self) -> Self` | Stretches this widget on the cross axis if it has no fixed size there. |
| `layout_priority(mut self, priority: f32) -> Self` | Sets the priority for keeping width when a row is too narrow. |
| `col_span(mut self, columns: u32) -> Self` | Spans `columns` columns of the `grid`. |
| `offset(mut self, x: impl Length, y: impl Length) -> Self` | Draws this widget `x` right and `y` down of its layout position, moving nothing else. |
| `justify_self_start(mut self) -> Self` | In a `stack`, aligns to the left. |
| `justify_self_center(mut self) -> Self` | In a `stack`, centers horizontally. |
| `justify_self_end(mut self) -> Self` | In a `stack`, aligns to the right. |
| `when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self` | Applies `f` when `condition` is true. |
| `when_some<T>(self, value: Option<T>, f: impl FnOnce(Self, T) -> Self) -> Self` | Applies `f` to the value when there is one. |
| `response(mut self) -> Response` | Places the widget and returns its full interaction result. |
| `clicked(self) -> bool` | Places the widget and returns whether it was clicked this frame. |
| `clicks(self) -> u32` | Places the widget and returns how many clicks in a row this frame's click completes, or 0; see [`Response::clicks`]. |
| `double_clicked(self) -> bool` | Places the widget and returns whether it was double-clicked this frame. |
| `secondary_clicked(self) -> bool` | Places the widget and returns whether it got a secondary (right) button press this frame. |
| `middle_clicked(self) -> bool` | Places the widget and returns whether a middle-button click completed on it this frame. |
| `hovered(self) -> bool` | Places the widget and returns whether the mouse pointer is over it. A touch does not hover. |
| `lost_focus(self) -> bool` | Places the widget and returns [`Response::lost_focus`]. |
| `released(self) -> bool` | Places the widget and returns [`Response::released`]. |
| `changed(self) -> bool` | Places the widget and returns whether its value changed this frame. |
| `submitted(self) -> bool` | Places the widget and returns [`Response::submitted`]. |
| `m(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.m(8)` |
| `mx(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mx(8)` |
| `my(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.my(8)` |
| `mt(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mt(8)` |
| `mr(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mr(8)` |
| `mb(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.mb(8)` |
| `ml(mut self, margin: impl Length) -> Self` | 转发同名样式方法，示例 `.ml(8)` |
| `absolute(mut self) -> Self` | 转发同名样式方法，示例 `.absolute().top(0).right(0)` |
| `top(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().top(-4)` |
| `right(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().right(-4)` |
| `bottom(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().bottom(0)` |
| `left(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().left(0)` |
| `inset(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset(4)` |
| `inset_x(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_x(0).bottom(0)` |
| `inset_y(mut self, distance: impl Length) -> Self` | 转发同名样式方法，示例 `.absolute().inset_y(0).left(0)` |

## 5. Style 样式全集

文件：`src/style.rs`。这些是样式的底层定义；容器 `Container` 通过 `styled!` 宏直接暴露其中的布局/内边距/间距/背景等方法（见 `Container` 明细），其他构建器可用 `.style(...)` 或 `ui.container(style)` 应用 `Style`。

| 方法签名 | 说明 |
|---|---|
| `row() -> Style` | Returns a row, its children centered vertically. |
| `stack() -> Style` | Returns a `stack`, aligned top left by default. |
| `grid_cols(columns: u32) -> Style` | Returns a full-width grid of `columns` equal columns, filled row by row. |
| `column() -> Style` | Returns a column, aligned top left. |
| `grid(column_min: impl Length) -> Style` | Returns a full-width grid of as many equal columns as fit, each at least `column_min` wide. |
| `w(mut self, width: impl Into<Sizing>) -> Style` | Sets the width rule. |
| `h(mut self, height: impl Into<Sizing>) -> Style` | Sets the height rule. |
| `size(mut self, width: impl Into<Sizing>, height: impl Into<Sizing>) -> Style` | Sets the width and height rules. |
| `w_fill(self) -> Style` | Takes the remaining width ([`Sizing::FILL`]). |
| `h_fill(self) -> Style` | Takes the remaining height. |
| `fill(self) -> Style` | Takes the remaining width and height. |
| `min_w(mut self, size: impl Length) -> Style` | Sets the minimum width, which overrides the width rule and content. |
| `max_w(mut self, size: impl Length) -> Style` | Sets the maximum width, wrapping text to it. `min_w` wins. |
| `min_h(mut self, size: impl Length) -> Style` | Sets the minimum height, which overrides the height rule and content. |
| `max_h(mut self, size: impl Length) -> Style` | Sets the maximum height. `min_h` wins over it. |
| `p(mut self, padding: impl Length) -> Style` | Sets all padding. |
| `px(mut self, padding: impl Length) -> Style` | Sets the horizontal padding. |
| `py(mut self, padding: impl Length) -> Style` | Sets the vertical padding. |
| `pt(mut self, padding: impl Length) -> Style` | Sets the top padding. |
| `pr(mut self, padding: impl Length) -> Style` | Sets the right padding. |
| `pb(mut self, padding: impl Length) -> Style` | Sets the bottom padding. |
| `pl(mut self, padding: impl Length) -> Style` | Sets the left padding. |
| `margin(mut self, margin: Edges) -> Style` | Sets the four margins separately. |
| `m(mut self, margin: impl Length) -> Style` | Sets all margins. |
| `mx(mut self, margin: impl Length) -> Style` | Sets the left and right margins. |
| `my(mut self, margin: impl Length) -> Style` | Sets the top and bottom margins. |
| `mt(mut self, margin: impl Length) -> Style` | Sets the top margin. |
| `mr(mut self, margin: impl Length) -> Style` | Sets the right margin. |
| `mb(mut self, margin: impl Length) -> Style` | Sets the bottom margin. |
| `ml(mut self, margin: impl Length) -> Style` | Sets the left margin. |
| `absolute(mut self) -> Style` | Takes the node out of its parent's layout: it takes no space, and is placed in its parent's box, padding included, by `top`, `right`, `bottom` and `left`. With both sides of an axis set, it spans between them; with one, it keeps its size against that side; with neither, it is aligned by `justify_self` and `align_self`, at the start by default. Its margins and `offset` still apply, it scrolls with its parent's content without extending how far it scrolls, and draws over the siblings declared before it. |
| `top(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's top edge. |
| `right(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's right edge. |
| `bottom(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's bottom edge. |
| `left(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's left edge. |
| `inset(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from all four of its parent's edges: `inset(0)` covers the parent. |
| `inset_x(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's left and right edges. |
| `inset_y(mut self, distance: impl Length) -> Style` | Sets the distance of an `absolute` node from its parent's top and bottom edges. |
| `padding(mut self, padding: Edges) -> Style` | Sets each side's padding. |
| `gap(mut self, gap: impl Length) -> Style` | Sets the spacing between children and between wrapped lines. |
| `justify_start(mut self) -> Style` | Places children at the start (default). |
| `justify_center(mut self) -> Style` | Centers children along the layout direction. |
| `justify_end(mut self) -> Style` | Places children at the end. |
| `justify_between(mut self) -> Style` | Spreads free space between children ([`Align::Between`]). |
| `justify_around(mut self) -> Style` | Spreads free space around children ([`Align::Around`]). |
| `justify_evenly(mut self) -> Style` | Spreads free space evenly ([`Align::Evenly`]). |
| `items_baseline(mut self) -> Style` | Aligns text baselines in a row ([`Align::Baseline`]). |
| `self_start(mut self) -> Style` | Aligns itself to the start across the layout (top in a stack). |
| `self_center(mut self) -> Style` | Centers itself across the layout (vertically in a stack). |
| `self_end(mut self) -> Style` | Aligns itself to the end across the layout (bottom in a stack). |
| `self_stretch(mut self) -> Style` | Stretches itself across the layout (vertically in a stack) if its size there is not fixed. |
| `justify_self_start(mut self) -> Style` | Aligns itself left in a stack. Ignored elsewhere. |
| `justify_self_center(mut self) -> Style` | Centers itself horizontally in a stack. Ignored elsewhere. |
| `justify_self_end(mut self) -> Style` | Aligns itself right in a stack. Ignored elsewhere. |
| `gap_x(mut self, gap: impl Length) -> Style` | Sets the horizontal gap, overriding `gap`. |
| `gap_y(mut self, gap: impl Length) -> Style` | Sets the vertical gap, overriding `gap`. |
| `layout_priority(mut self, priority: f32) -> Style` | Sets the priority for keeping width when a row is too narrow. |
| `col_span(mut self, columns: u32) -> Style` | Spans `columns` columns of its `grid`. |
| `offset(mut self, x: impl Length, y: impl Length) -> Style` | Shifts the element right and down, or back with negative values. Nothing else moves. |
| `aspect_ratio(mut self, ratio: f32) -> Style` | Sets the width to height ratio. |
| `items_start(mut self) -> Style` | Aligns children to the start across the layout (default for columns). |
| `items_center(mut self) -> Style` | Centers children across the layout (default for rows). |
| `items_end(mut self) -> Style` | Aligns children to the end across the layout. |
| `items_stretch(mut self) -> Style` | Stretches children across the layout unless their size there is fixed. |
| `center(self) -> Style` | Centers children both ways. |
| `flex_row(mut self) -> Style` | Lays out horizontally. |
| `flex_col(mut self) -> Style` | Lays out vertically. |
| `flex_wrap(mut self) -> Style` | Wraps a full row. |
| `bg(mut self, color: Color) -> Style` | Sets the background color. |
| `bg_gradient(mut self, gradient: Gradient) -> Style` | Paints `gradient` over the background color, inside a solid border and under a dashed or dotted one. |
| `rounded(mut self, radius: impl Length) -> Style` | Sets the radius of every corner. Above half the height, the ends are fully round. |
| `rounded_t(mut self, radius: impl Length) -> Style` | Sets the radius of the top corners. |
| `rounded_r(mut self, radius: impl Length) -> Style` | Sets the radius of the right corners. |
| `rounded_b(mut self, radius: impl Length) -> Style` | Sets the radius of the bottom corners. |
| `rounded_l(mut self, radius: impl Length) -> Style` | Sets the radius of the left corners. |
| `rounded_tl(mut self, radius: impl Length) -> Style` | Sets the radius of the top left corner. |
| `rounded_tr(mut self, radius: impl Length) -> Style` | Sets the radius of the top right corner. |
| `rounded_br(mut self, radius: impl Length) -> Style` | Sets the radius of the bottom right corner. |
| `rounded_bl(mut self, radius: impl Length) -> Style` | Sets the radius of the bottom left corner. |
| `border(mut self, width: impl Length, color: Color) -> Style` | Sets a border drawn inside the edges. |
| `border_dashed(mut self) -> Style` | Draws the border in dashes, spaced evenly around the edges. |
| `border_dotted(mut self) -> Style` | Draws the border in round dots, spaced evenly around the edges. |
| `border_solid(mut self) -> Style` | Draws the border as one line, the default. |
| `overflow_hidden(mut self) -> Style` | Clips children beyond the node's bounds, following its corner radius when rounded. |
| `shadow(mut self, blur: impl Length, offset: impl Length, color: Color) -> Style` | Sets a shadow. |
| `ring(mut self, width: impl Length, color: Color) -> Style` | Sets the focus ring outside the border. |
| `opacity(mut self, opacity: f32) -> Style` | Sets the subtree opacity (0–1). |
| `when(self, condition: bool, f: impl FnOnce(Style) -> Style) -> Style` | Applies `f` when `condition` is true. |
| `when_some<T>(self, value: Option<T>, f: impl FnOnce(Style, T) -> Style) -> Style` | Applies `f` if there is a value. |
| `focus_ring(self, theme: &Theme, t: f32) -> Style` | Adds the theme's focus ring at strength `t` from 0 to 1, as every focusable widget shows it. The ring follows the corner radius, and goes inside the box where the window's edge would cut it, as around a window button in a corner. Give it the strength from `Response::focus_ring`, which fades in. |
| `item(theme: &Theme, lit: f32) -> Style` | A row as in a menu, list, tree, sidebar or accordion: the theme's row height, which grows with larger text, a small radius, and the muted fill at strength `lit` from 0 to 1, as under the pointer. |
| `dimmed(self, theme: &Theme, disabled: bool) -> Style` | Fades the subtree when `disabled`, as every disabled widget looks. |

## 6. IconName 图标清单（按分类）

来源：`icons/lib.rs`（`cpui-icons 0.2.0`）。`cpui::IconName` 重导出了 `IconName`。
用法：`ui.icon(IconName::Search)`、`ui.button("搜索").icon(IconName::Search)`、`ui.button("").icon(IconName::X).icon_only().tooltip("关闭")`。

### Time（7）

`AlarmClock`、`Calendar`、`CalendarCheck`、`Clock`、`History`、`Hourglass`、`Timer`

### Status（9）

`Alert`、`Ban`、`Error`、`Help`、`Info`、`InfoLetter`、`Loader`、`Success`、`Warning`

### Text（31）

`AlignCenter`、`AlignJustify`、`AlignLeft`、`AlignRight`、`Bold`、`Callout`、`Details`、`Divider`、`Font`、`Format`、`Heading1`、`Heading2`、`Heading3`、`Highlight`、`Indent`、`InlineMath`、`Italic`、`List`、`ListOrdered`、`Markdown`、`Outdent`、`Quote`、`Sigma`、`SquareCheck`、`Strikethrough`、`Table`、`TableOfContents`、`Text`、`Type`、`Underline`、`WholeWord`

### Development（20）

`AngleBrackets`、`Braces`、`Brackets`、`Bug`、`Cloud`、`Code`、`Commit`、`Containers`、`Cube`、`Diagram`、`GitBranch`、`KeyValue`、`Package`、`Prompt`、`Regex`、`Rocket`、`SymbolField`、`Tag`、`Worktree`、`Wrench`

### Actions（44）

`Archive`、`Bookmark`、`Check`、`ClearResults`、`Clipboard`、`ClipboardCheck`、`Close`、`Copy`、`Download`、`DownloadLine`、`Edit`、`ExternalLink`、`Eye`、`EyeOff`、`Filter`、`Gear`、`GripHorizontal`、`GripVertical`、`Link`、`Locate`、`LogIn`、`LogOut`、`Minus`、`MinusCircle`、`More`、`Pin`、`Plus`、`PlusCircle`、`Power`、`Printer`、`Replace`、`ReplaceAll`、`Save`、`Scissors`、`Search`、`Send`、`Settings`、`Share`、`Trash`、`Unlink`、`Upload`、`UploadLine`、`ZoomIn`、`ZoomOut`

### Arrows（33）

`ArrowDown`、`ArrowDownLeft`、`ArrowLeft`、`ArrowLeftRight`、`ArrowRight`、`ArrowUp`、`ArrowUpRight`、`ChevronDown`、`ChevronLeft`、`ChevronRight`、`ChevronUp`、`ChevronUpDown`、`ChevronsLeft`、`ChevronsRight`、`CollapseAll`、`CollapseDown`、`CollapseLeft`、`CollapseRight`、`CollapseUp`、`Expand`、`ExpandAll`、`Move`、`Redo`、`Refresh`、`Repeat`、`ReturnKey`、`Rollback`、`RotateCcw`、`Shrink`、`Shuffle`、`Sort`、`Sync`、`Undo`

### Symbols（15）

`Asterisk`、`AtSign`、`Award`、`Circle`、`Coffee`、`Hash`、`Heart`、`Infinity`、`Lightbulb`、`Percent`、`Smile`、`Star`、`ThumbsDown`、`ThumbsUp`、`Triangle`

### Devices（17）

`Battery`、`BatteryLow`、`Bluetooth`、`Cpu`、`Database`、`HardDrive`、`Keyboard`、`Laptop`、`Monitor`、`Mouse`、`Server`、`Smartphone`、`Tablet`、`Terminal`、`Usb`、`Wifi`、`WifiOff`

### Communication（9）

`Bell`、`BellOff`、`Inbox`、`Mail`、`MessageCircle`、`MessageSquare`、`Paperclip`、`Phone`、`Rss`

### Design（7）

`Brush`、`Crop`、`Eraser`、`Layers`、`Palette`、`PenTool`、`Pipette`

### Places（8）

`Building`、`Compass`、`Flag`、`Globe`、`Home`、`Map`、`MapPin`、`Navigation`

### Media（20）

`Camera`、`FastForward`、`Film`、`Headphones`、`Image`、`Mic`、`MicOff`、`Music`、`MusicNote`、`Pause`、`Play`、`PlaySquare`、`Rewind`、`SkipBack`、`SkipForward`、`Stop`、`Video`、`Volume`、`VolumeHigh`、`VolumeOff`

### Layout（16）

`Card`、`Compare`、`FloatingWindow`、`ListTree`、`Menu`、`Modules`、`PanelBottom`、`PanelBottomToEditor`、`PanelRight`、`PanelRightToEditor`、`Sidebar`、`SidebarCollapsed`、`SingleColumn`、`SplitView`、`WindowMaximize`、`WindowRestore`

### Nature（11）

`CloudRain`、`Contrast`、`Droplet`、`Flame`、`Leaf`、`Moon`、`Snowflake`、`Sparkle`、`Sun`、`Umbrella`、`Zap`

### Commerce（8）

`CreditCard`、`DollarSign`、`Gift`、`Receipt`、`ShoppingBag`、`ShoppingCart`、`Truck`、`Wallet`

### Files（31）

`File`、`FileArchive`、`FileAudio`、`FileBinary`、`FileCode`、`FileConfig`、`FileData`、`FileDocker`、`FileFont`、`FileGit`、`FileImage`、`FileInfo`、`FileJson`、`FileKey`、`FileLicense`、`FileLock`、`FileMarkdown`、`FileOpen`、`FilePackage`、`FilePlus`、`FileShell`、`FileText`、`FileVideo`、`Files`、`Folder`、`FolderOpen`、`FolderPlus`、`Folders`、`IgnoredFiles`、`Symlink`、`Zipper`

### Account（11）

`Key`、`Lock`、`LockKeyhole`、`Shield`、`ShieldCheck`、`Unlock`、`User`、`UserCheck`、`UserMinus`、`UserPlus`、`Users`

合计 297 个图标变体。
