import { defineConfig } from "vitepress";

export default defineConfig({
  title: "OpenTTD Cluster",
  description: "High-performance OpenTTD/JGRPP multiplayer server runtime.",
  cleanUrls: true,
  lastUpdated: true,
  srcExclude: ["superpowers/**"],
  markdown: {
    theme: {
      light: "github-light",
      dark: "github-dark",
    },
  },
  themeConfig: {
    logo: { src: "/otc-mark.svg", width: 24, height: 24 },
    search: {
      provider: "local",
    },
    socialLinks: [
      { icon: "github", link: "https://github.com/Maicarons/Openttd-Cluster" },
    ],
    locales: {
      root: {
        nav: [
          { text: "Downloads", link: "/download" },
          {
            text: "Docs",
            items: [
              { text: "Getting Started", link: "/getting-started" },
              { text: "JGRPP Client Guide", link: "/jgrpp-otc-client" },
              { text: "Runtime Web UI", link: "/runtime-web-ui" },
              { text: "Track JGRPP Upstream", link: "/jgrpp-upstream" },
              { text: "Architecture", link: "/architecture" },
            ],
          },
          {
            text: "Reference",
            items: [
              { text: "Game Protocol", link: "/protocol-game" },
              { text: "Admin Protocol", link: "/protocol-admin" },
              { text: "State Machine", link: "/server-state-machine" },
              { text: "FFI", link: "/ffi" },
              { text: "Linking", link: "/linking" },
              { text: "Crypto", link: "/crypto" },
              { text: "Performance", link: "/performance" },
            ],
          },
          { text: "中文", link: "/zh/" },
        ],
        sidebar: {
          "/": [
            {
              text: "Overview",
              items: [
                { text: "Home", link: "/" },
                { text: "Downloads", link: "/download" },
                { text: "Getting Started", link: "/getting-started" },
                { text: "JGRPP Client Guide", link: "/jgrpp-otc-client" },
                { text: "Runtime Web UI", link: "/runtime-web-ui" },
                { text: "Track JGRPP Upstream", link: "/jgrpp-upstream" },
              ],
            },
            {
              text: "Reference",
              items: [
                { text: "Architecture", link: "/architecture" },
                { text: "Protocol", link: "/protocol-game" },
                { text: "Admin Protocol", link: "/protocol-admin" },
                { text: "State Machine", link: "/server-state-machine" },
                { text: "FFI", link: "/ffi" },
                { text: "Linking", link: "/linking" },
                { text: "Crypto", link: "/crypto" },
                { text: "Performance", link: "/performance" },
                { text: "Tasks", link: "/tasks" },
              ],
            },
          ],
        },
      },
      zh: {
        nav: [
          { text: "下载", link: "/zh/download" },
          {
            text: "文档",
            items: [
              { text: "入门指南", link: "/zh/getting-started" },
              { text: "JGRPP 客户端指南", link: "/zh/jgrpp-otc-client" },
              { text: "运行时 Web 端", link: "/zh/runtime-web-ui" },
              { text: "跟进 JGRPP 上游", link: "/zh/jgrpp-upstream" },
              { text: "架构", link: "/zh/architecture" },
            ],
          },
          {
            text: "参考",
            items: [
              { text: "游戏协议", link: "/zh/protocol-game" },
              { text: "管理协议", link: "/zh/protocol-admin" },
              { text: "状态机", link: "/zh/server-state-machine" },
              { text: "FFI", link: "/zh/ffi" },
              { text: "链接", link: "/zh/linking" },
              { text: "加密", link: "/zh/crypto" },
              { text: "性能", link: "/zh/performance" },
            ],
          },
          { text: "English", link: "/" },
        ],
        sidebar: {
          "/zh/": [
            {
              text: "概览",
              items: [
                { text: "首页", link: "/zh/" },
                { text: "下载", link: "/zh/download" },
                { text: "入门", link: "/zh/getting-started" },
                { text: "JGRPP 客户端指南", link: "/zh/jgrpp-otc-client" },
                { text: "运行时 Web 端", link: "/zh/runtime-web-ui" },
                { text: "跟进 JGRPP 上游", link: "/zh/jgrpp-upstream" },
              ],
            },
            {
              text: "参考",
              items: [
                { text: "架构", link: "/zh/architecture" },
                { text: "协议", link: "/zh/protocol-game" },
                { text: "管理协议", link: "/zh/protocol-admin" },
                { text: "状态机", link: "/zh/server-state-machine" },
                { text: "FFI", link: "/zh/ffi" },
                { text: "链接", link: "/zh/linking" },
                { text: "加密", link: "/zh/crypto" },
                { text: "性能", link: "/zh/performance" },
                { text: "任务", link: "/zh/tasks" },
              ],
            },
          ],
        },
      },
    },
  },
  locales: {
    root: {
      label: "English",
      lang: "en-US",
    },
    zh: {
      label: "简体中文",
      lang: "zh-CN",
      link: "/zh/",
    },
  },
});
