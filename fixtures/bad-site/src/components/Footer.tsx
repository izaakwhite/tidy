export default function Footer() {
  return (
    <footer className="mt-auto py-8 bg-gray-100">
      <ul className="footer-links">
        <li><a className="site-link" href="/terms">Terms</a></li>
        <li><a className="site-link" href="/privacy">Privacy</a></li>
      </ul>
      <p style={{ fontSize: '14px', color: '#6B7280' }}>&copy; 2026 BadSite</p>
      <p className="text-right">Made with questionable taste.</p>
    </footer>
  );
}
