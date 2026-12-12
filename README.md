# docklet-ext-chart

[Docklet](https://github.com/SliverKeigo/docklet-app) 的可选 **查询结果图表可视化（Chart）** 扩展（纯 Rust 实现，零运行期依赖，单文件 < 500 KB）。预编译发布覆盖 macOS（`arm64` / `x64`）、Linux（`x64`）与 Windows（`x64`）。

## 功能特性

- **一键把 SQL 查询结果变成清晰图表**（查询结果面板标题栏 →「可视化图表」或 `⌘P`）：自动识别分类/日期列与数值指标列（兼容 Oracle / PG / MySQL / SQL Server / SQLite 驱动返回的字符串格式数字），自动推荐最合适的图表类型（时间趋势推荐折线图、少量正向分类推荐环形占比图、长标签推荐横向条形图、常规对比推荐柱状图）。
- **多系列对比与自动聚合**：支持手动指定 X 轴分类列与多个 Y 轴数值列、升/降序重排，以及自动将超出 Top N 的尾部条目汇总为「其他 (N 项)」，保证数百行查询也能清晰展示。
- **丰富的预览与导出**：
  - 应用内 GPU 画布交互预览（悬停查看精确数值与占比）并支持 **2x 高清 PNG** 导出；
  - 内置统计摘要视图（总计、均值、最大/最小项与占比条）；
  - 一键导出 **纯矢量 `.svg` 图表** 与 **离线单文件交互 `.html` 数据报表**（含汇总卡片与可搜索明细表）。

## 安装

在 Docklet 的 **设置 → 扩展** 中找到「查询结果图表可视化 (Chart)」点击手动安装即可（永不静默自动下载），或本地构建后选择 **从本地目录安装…**。

## 本地开发与测试

```sh
cargo test
cargo build --release
mkdir -p dist/query-chart
cp target/release/docklet-ext-chart manifest.json dist/query-chart/
```

## License

[MIT](./LICENSE)
