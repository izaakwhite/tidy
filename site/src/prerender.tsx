import { renderToString } from "react-dom/server";
import { App, type Page } from "./App";

export const render = (page: Page) => renderToString(<App page={page} />);
