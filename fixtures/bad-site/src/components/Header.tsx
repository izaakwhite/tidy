export default function Header() {
  return (
    <header
      className="flex items-center justify-between px-6 py-4 bg-white shadow"
      style={{ zIndex: 50, backdropFilter: 'blur(4px)' }}
    >
      <a href="/" className="site-link font-bold text-xl">
        BadSite
      </a>
      <nav className="flex-row">
        <a href="#pricing" className="site-link">Pricing</a>
        <a href="#about" className="site-link site-link">About</a>
        <button className="btn btn primary">Sign up</button>
      </nav>
    </header>
  );
}
