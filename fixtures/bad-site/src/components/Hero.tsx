export default function Hero() {
  return (
    <section className="hero-box py-16">
      <h1 className="legacy-heading" style={{ textAlign: 'center', color: '#333' }}>
        Build worse websites, faster
      </h1>
      <p style={{ color: '#333', textAlign: 'center', fontSize: '18px' }}>
        The only framework that ships bugs by default.
      </p>
      <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
        <button className="btn btn-primary">Get started</button>
        <span className="muted">No credit card required.</span>
      </div>
    </section>
  );
}
