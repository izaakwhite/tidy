import { Changes } from "./Changes";
import { Home } from "./Home";
import { Footer, Header } from "./Layout";
import { StyleGuide } from "./StyleGuide";

export type Page = "home" | "changes" | "style";

const pages = { home: Home, changes: Changes, style: StyleGuide };

export function App({ page }: { page: Page }) {
  const Content = pages[page];
  return (
    <>
      <Header page={page} />
      <main>
        <Content />
      </main>
      <Footer />
    </>
  );
}
