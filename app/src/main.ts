import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import MediaWidget from "./components/MediaWidget.svelte";

const media = new URLSearchParams(location.search).get("view") === "media";
if (media) document.documentElement.classList.add("media-overlay");
mount(media ? MediaWidget : App, {
  target: document.getElementById("app")!,
});
