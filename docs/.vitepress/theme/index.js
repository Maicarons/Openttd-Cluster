import DefaultTheme from "vitepress/theme";
import "./style.css";
import ReleaseDownloads from "./components/ReleaseDownloads.vue";

/** @type {import('vitepress').Theme} */
export default {
  ...DefaultTheme,
  enhanceApp({ app }) {
    app.component("ReleaseDownloads", ReleaseDownloads);
  },
};
