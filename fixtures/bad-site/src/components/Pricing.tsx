const plans = [
  { name: 'Hobby', price: 0 },
  { name: 'Pro', price: 29 },
];

export default function Pricing() {
  return (
    <section id="pricing" className="py-12">
      <h2 className="legacy-title">Pricing</h2>
      <div className="grid grid-cols-2 gap-4">
        {plans.map((plan) => (
          <div key={plan.name} className="theme-surface">
            <span className="badge">{plan.name}</span>
            <div className="price-tag">${plan.price}</div>
            <div className="notice-panel" style={{ fontStyle: 'italic', marginLeft: '3px' }}>
              Billed monthly
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
