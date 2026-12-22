import { hydrateRoot, createRoot } from "react-dom/client";
import { App, type Page } from "./App";
import "./styles.css";

const root = document.getElementById("root");
if (root) {
  const app = <App page={root.dataset.page as Page} />;
  if (root.firstElementChild) {
    hydrateRoot(root, app);
  } else {
    root.textContent = "";
    createRoot(root).render(app);
  }
}
