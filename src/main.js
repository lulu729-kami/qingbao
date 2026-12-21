import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";

// 默认暗色主题：挂载前先应用，避免首帧闪白
if (localStorage.getItem("mudu-theme") !== "light") {
  document.documentElement.classList.add("dark");
}

mount(App, { target: document.getElementById("app"), renderer: undefined });
