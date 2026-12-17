const cx = (...names: (string | false)[]) => names.filter(Boolean).join(' ');

export default function StyleFight({ active = false }: { active?: boolean }) {
  return (
    <section className="fight-panel">
      <h2 className="fight-title" style={{ color: '#1d4ed8' }}>Plans</h2>
      <p className="fight-label" style={{ fontWeight: 400 }}>Monthly</p>
      <span className="fight-tag" style={{ borderRadius: '4px' }}>New</span>
      <a
        className="fight-link"
        href="#plans"
        style={{ textDecoration: 'none' }}
      >
        Compare plans
      </a>
      <p className="fight-note" style={{ color: '#0f766e !important' }}>Billed yearly.</p>
      <div className={cx('fight-banner', active && 'is-active')} style={{ background: '#ecfeff' }}>
        Limited offer
      </div>
      <div className="fight-card" style={{ color: '#374151' }}>Card body</div>
      <div className="u-hidden">Hidden until opened</div>
      <p style={{ color: '#6d28d9' }}>No classes here.</p>
    </section>
  );
}
