interface CardProps {
  title: string;
  body: string;
  progress?: number;
}

export default function Card({ title, body, progress = 40 }: CardProps) {
  return (
    <div className="card card p-4 shadow">
      <h3 className="card-title">{title}</h3>
      <p className="text-gray-600 text-sm text-gray-600">{body}</p>
      <div className="h-2 bg-gray-200 rounded">
        <div className="h-2 bg-blue-500 rounded" style={{ width: `${progress}%` }} />
      </div>
      <p style={{ textAlign: 'right' }}>Learn more</p>
    </div>
  );
}
