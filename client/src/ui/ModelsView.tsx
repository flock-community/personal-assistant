import type { ModelOption, ModelsOverview } from "../capture/port";
import { fitText, gb, startCell, type StartCell } from "./models";

const CELL = "border-b border-line px-3 py-2 text-left align-top";

function tags(option: ModelOption): string[] {
  return [option.recommended && "Recommended", option.running && "Running", option.onDisk && "On disk"].filter(
    (tag) => tag !== false,
  );
}

function StartCellView({ cell, switching, onUse }: { cell: StartCell; switching: boolean; onUse: () => void }) {
  switch (cell.kind) {
    case "use":
      return (
        <button type="button" disabled={switching} onClick={onUse} className="cursor-pointer rounded border border-line px-3 py-1 text-ink disabled:cursor-default disabled:opacity-50">
          Use
        </button>
      );
    case "command":
      return <code className="text-xs break-normal whitespace-nowrap">{cell.command}</code>;
    case "none":
      return null;
  }
}

/** The machine the model server runs on and how well each catalog model fits it. */
export function ModelsView({
  overview,
  switching,
  onUse,
}: {
  overview: ModelsOverview;
  /** A switch is in flight, so Use is disabled. */
  switching: boolean;
  onUse: (serveName: string) => void;
}) {
  const { machine, contextTokens, running, models } = overview;
  const runningInCatalog = models.some((model) => model.running);
  return (
    <article aria-label="Models" className="mx-auto w-full max-w-5xl p-4 text-ink">
      <h1 className="mt-0 mb-2 text-xl font-semibold">Models</h1>
      <p className="m-0 break-words text-muted">
        {machine.description} · {gb(machine.memoryBytes)} · GPU budget {gb(machine.gpuBudgetBytes)} · context{" "}
        {contextTokens} tokens
      </p>
      {running !== undefined && (
        <p className="mt-1 mb-0 break-words">
          Running: {running}
          {!runningInCatalog && " (not in the catalog)"}
        </p>
      )}
      <div role="region" aria-label="Models table" tabIndex={0} className="mt-4 overflow-x-auto">
        <table className="w-full border-collapse text-sm">
          <thead>
            <tr>
              {["Model", "Size", "Needs", "Fit", "Start"].map((heading) => (
                <th key={heading} scope="col" className={`${CELL} font-semibold`}>
                  {heading}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {models.map((model) => (
              <tr key={model.name}>
                <th scope="row" className={`${CELL} font-normal`}>
                  <div>{model.name}</div>
                  {tags(model).map((tag) => (
                    <span key={tag} className="mr-1 text-xs text-muted">
                      {tag}
                    </span>
                  ))}
                </th>
                <td className={`${CELL} whitespace-nowrap`}>{gb(model.sizeBytes)}</td>
                <td className={`${CELL} whitespace-nowrap`}>{gb(model.neededBytes)}</td>
                <td className={CELL}>{fitText(model)}</td>
                <td className={CELL}>
                  <StartCellView cell={startCell(overview.switchable, model)} switching={switching} onUse={() => onUse(model.serveName)} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </article>
  );
}
