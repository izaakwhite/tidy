export default function ConflictBadge() {
  return (
    <div className="flex items-center justify-between">
      <span className="p-2 p-4">Padding twice</span>
      <span className="md:p-2 md:p-4">Padding twice at md</span>
      <span className="p-4 px-2">Padding, then horizontal padding</span>
      <span className="text-red-500 text-blue-600">Two text colours</span>
      <span className="!w-4 !w-[3px]">Important, arbitrary width</span>
      <span className="pill tag-tight">Same-file stylesheet conflict</span>
      <div className="card frame">Cross-file stylesheet conflict</div>
      <span className="p-2 md:p-4">Clean: different variants</span>
      <span className="text-sm text-red-500">Clean: size and colour</span>
      <button className="btn btn--large">Clean: modifier</button>
      <span className="px-2 py-4">Clean: different sides</span>
    </div>
  );
}
