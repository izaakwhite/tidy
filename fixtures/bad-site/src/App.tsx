import Header from './components/Header';
import Hero from './components/Hero';
import Card from './components/Card';
import Pricing from './components/Pricing';
import Footer from './components/Footer';

export default function App() {
  return (
    <div className="flex flex-col min-h-screen">
      <Header />
      <main className="container mx-auto p-4 flex p-4 flex-col">
        <Hero />
        <section className="grid grid-cols-3 gap-6 grid-cols-3">
          <Card title="Fast" body="Ships in a day." />
          <Card title="Cheap" body="Costs very little." />
          <Card title="Good" body="Pick all three." />
        </section>
        <Pricing />
      </main>
      <Footer />
    </div>
  );
}
