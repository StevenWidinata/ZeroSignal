import type { BlockFinish } from "../../api/types";
import ResultsCard from "../../components/run/ResultsCard";
import { itemName } from "./items";
import { END_TEXT, playTime } from "./prefs";

/** Runs shorter than this many ticks (10 s) pay nothing. */
const MIN_REWARD_TICKS = 600;

interface Props {
  result: BlockFinish;
  onAgain: (() => void) | null;
  onMenu: () => void;
}

export default function Results({ result, onAgain, onMenu }: Props) {
  const s = result.summary;
  const short = s.ticks < MIN_REWARD_TICKS;
  return (
    <ResultsCard
      pose={result.new_best ? "cheer" : s.score > 0 ? "wave" : "sad"}
      label={<>Endless · {s.ended_by ? END_TEXT[s.ended_by] : ""}</>}
      score={s.score}
      newBest={result.new_best}
      previousBest={result.previous_best}
      drop={result.drop ? itemName(result.drop) : null}
      onAgain={onAgain}
      onMenu={onMenu}
      menuLabel="Back to menu"
    >
      <dl className="wam-stats">
        <div>
          <dt>Lines</dt>
          <dd>{s.lines}</dd>
        </div>
        <div>
          <dt>Level</dt>
          <dd>{s.level}</dd>
        </div>
        <div>
          <dt>Longest chain</dt>
          <dd>{s.max_chain > 1 ? `×${s.max_chain}` : s.max_chain === 1 ? "none" : "–"}</dd>
        </div>
        <div>
          <dt>Pieces</dt>
          <dd>{s.pieces}</dd>
        </div>
        <div>
          <dt>Time</dt>
          <dd>{playTime(s.ticks)}</dd>
        </div>
      </dl>
      {short && <p className="wam-hint">Runs shorter than 10 seconds still score, but don't pay rewards or count for quests.</p>}
    </ResultsCard>
  );
}
