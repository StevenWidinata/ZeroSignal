import { useEffect, useState } from "react";
import PingNote from "../mascot/PingNote";
import { Link } from "react-router-dom";
import { api } from "../api/client";
import type { StatsLevelRow, StatsSeries, StatsView } from "../api/types";
import { formatTime } from "../games/minefield/logic";
import { formatTime as formatClock } from "../games/sudoku/logic";
import { findGame } from "../platform/registry";
import { DIFFICULTY_NAME, MF_LEVEL, MM_SIZE, PP_BOARD, SD_LEVEL, boardLabel, sumBoards, winRate } from "./statsLogic";
import BackButton from "../components/BackButton";

const fmt = (n: number) => n.toLocaleString();

function RateBar({ won, played, label }: { won: number; played: number; label: string }) {
  const pct = winRate(won, played);
  return (
    <div className="stats-rate">
      <div className="quest-bar" role="progressbar" aria-label={`${label} win rate`} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
        <span style={{ width: `${pct}%` }} />
      </div>
      <strong>{pct}%</strong>
    </div>
  );
}

function GameCard({ id, children, played }: { id: string; children: React.ReactNode; played: boolean }) {
  const game = findGame(id);
  // Coming-soon games get their card at launch.
  if (!game || game.meta.status !== "live") return null;
  return (
    <section className="panel stats-card">
      <div className="stats-card-head">
        <h2>
          <span aria-hidden="true">{game.meta.icon}</span> {game.meta.title}
        </h2>
        <div className="stats-card-links">
          <Link to={`/leaderboard/${id}`} className="btn btn-ghost btn-sm">
            🏆 Board
          </Link>
          <Link to={`/play/${id}`} className="btn btn-green btn-sm">
            ▶ Play
          </Link>
        </div>
      </div>
      {played ? children : <p className="stats-empty">Not played yet. Your records show up here after your first game.</p>}
    </section>
  );
}

const LEVEL_NAME: Record<string, string> = { easy: "Easy", medium: "Medium", hard: "Hard", master: "Master" };

/** Games vs Zero-Bot per level, with a win-rate bar. */
function LevelTable({ rows, withDraws }: { rows: StatsLevelRow[]; withDraws: boolean }) {
  if (rows.length === 0) return <p className="stats-empty">No games vs Zero-Bot yet.</p>;
  return (
    <div className="board-table-wrap">
      <table className="board-table stats-table">
        <thead>
          <tr>
            <th scope="col">Zero-Bot</th>
            <th scope="col">Games</th>
            <th scope="col">Won</th>
            {withDraws && <th scope="col">Drawn</th>}
            <th scope="col">Win rate</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.level}>
              <th scope="row">{LEVEL_NAME[r.level] ?? r.level}</th>
              <td className="num">{r.played}</td>
              <td className="num">{r.won}</td>
              {withDraws && <td className="num">{r.drawn}</td>}
              <td>
                <RateBar won={r.won} played={r.played} label={LEVEL_NAME[r.level] ?? r.level} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function SeriesTable({ rows, withDraws }: { rows: StatsSeries[]; withDraws: boolean }) {
  return (
    <div className="board-table-wrap">
      <table className="board-table stats-table">
        <thead>
          <tr>
            <th scope="col">AI level</th>
            <th scope="col">Series</th>
            <th scope="col">Won</th>
            <th scope="col">Lost</th>
            {withDraws && <th scope="col">Drawn</th>}
            <th scope="col">Win rate</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.difficulty}>
              <th scope="row">{DIFFICULTY_NAME[r.difficulty] ?? r.difficulty}</th>
              <td className="num">{r.played}</td>
              <td className="num">{r.won}</td>
              <td className="num">{r.lost}</td>
              {withDraws && <td className="num">{r.drawn}</td>}
              <td>
                <RateBar won={r.won} played={r.played} label={DIFFICULTY_NAME[r.difficulty] ?? r.difficulty} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** Your own records across every game. */
export default function Stats() {
  const [stats, setStats] = useState<StatsView | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .stats()
      .then(setStats)
      .catch((e) => setError(e instanceof Error ? e.message : "could not load your stats"));
  }, []);

  const head = (
    <div className="page-head">
      <div>
        <BackButton />
        <h1 style={{ marginTop: 12 }}>📊 Your stats</h1>
        <p>Every number comes from results the server checked itself.</p>
      </div>
    </div>
  );

  if (error)
    return (
      <>
        {head}
        <div className="error" role="alert">
          <PingNote pose="dizzy">{error}</PingNote>
        </div>
      </>
    );
  if (!stats)
    return (
      <>
        {head}
        <div className="loading">Loading your stats</div>
      </>
    );

  const s = stats;
  const cf = s.series.filter((r) => r.game === "connect-four");
  const ttt = s.series.filter((r) => r.game === "tic-tac-toe");
  const ab = sumBoards(s.boards, "sling-squad");
  const wamBoards = s.boards.filter((b) => b.game_id === "whack-a-mole");
  const mfBoards = s.boards.filter((b) => b.game_id === "minefield");
  const sdBoards = s.boards.filter((b) => b.game_id === "sudoku");
  const boards2048 = s.boards.filter((b) => b.game_id === "2048");
  const snakeBoards = s.boards.filter((b) => b.game_id === "snake-signal");
  // The Campaign board (2) packs stars and score into one number: shown above instead.
  const brickBoards = s.boards.filter((b) => b.game_id === "brick-breaker" && b.level !== 2);
  const flapBoards = s.boards.filter((b) => b.game_id === "signal-flap");
  const ppBoards = s.boards.filter((b) => b.game_id === "pixel-picross");
  const totalGames =
    s.series.reduce((n, r) => n + r.played, 0) +
    ab.rounds +
    s.whack.rounds +
    s.minefield.reduce((n, r) => n + r.played, 0) +
    s.sudoku.reduce((n, r) => n + r.played, 0) +
    s.memory.reduce((n, r) => n + r.played, 0) +
    s.g2048.games +
    s.snake.runs +
    s.brick.runs +
    s.flap.runs +
    s.rally.matches +
    s.block.runs +
    s.block.versus_played +
    s.picross.sizes.reduce((n, r) => n + r.played, 0) +
    s.picross.races +
    s.chess.levels.reduce((n, r) => n + r.played, 0) +
    s.checkers.levels.reduce((n, r) => n + r.played, 0) +
    s.sonar.levels.reduce((n, r) => n + r.played, 0);

  return (
    <div className="stats-page">
      {head}

      <dl className="wam-stats stats-overview">
        <div>
          <dt>Level</dt>
          <dd>
            {s.level} <small>({fmt(s.xp)} XP)</small>
          </dd>
        </div>
        <div>
          <dt>Games finished</dt>
          <dd>{fmt(totalGames)}</dd>
        </div>
        <div>
          <dt>Coins earned</dt>
          <dd>{fmt(s.coins_earned)} 🪙</dd>
        </div>
        <div>
          <dt>Coins spent</dt>
          <dd>{fmt(s.coins_spent)} 🪙</dd>
        </div>
        <div>
          <dt>Tokens earned</dt>
          <dd>{fmt(s.tokens_earned)}</dd>
        </div>
        <div>
          <dt>Best login streak</dt>
          <dd>{s.best_login_streak} days</dd>
        </div>
        <div>
          <dt>Quests claimed</dt>
          <dd>{fmt(s.quests_claimed)}</dd>
        </div>
        <div>
          <dt>Achievements</dt>
          <dd>{s.achievements_claimed}</dd>
        </div>
        <div>
          <dt>Playing since</dt>
          <dd>{new Date(s.joined).toLocaleDateString()}</dd>
        </div>
      </dl>

      <div className="stats-grid">
        <GameCard id="connect-four" played={cf.length > 0}>
          <SeriesTable rows={cf} withDraws={false} />
        </GameCard>

        <GameCard id="tic-tac-toe" played={ttt.length > 0}>
          <SeriesTable rows={ttt} withDraws />
        </GameCard>

        <GameCard id="sling-squad" played={ab.rounds > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Rounds</dt>
              <dd>{fmt(ab.rounds)}</dd>
            </div>
            <div>
              <dt>Best score</dt>
              <dd>{fmt(ab.best)}</dd>
            </div>
            <div>
              <dt>Average</dt>
              <dd>{fmt(ab.average)}</dd>
            </div>
          </dl>
        </GameCard>

        <GameCard id="whack-a-mole" played={s.whack.rounds > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Rounds</dt>
              <dd>{fmt(s.whack.rounds)}</dd>
            </div>
            <div>
              <dt>Best combo</dt>
              <dd>{s.whack.best_streak ?? 0}</dd>
            </div>
            <div>
              <dt>FEVER rounds</dt>
              <dd>{fmt(s.whack.fever_rounds)}</dd>
            </div>
            <div>
              <dt>Golden moles</dt>
              <dd>{fmt(s.whack.golden_hits ?? 0)}</dd>
            </div>
            <div>
              <dt>Longest Survival</dt>
              <dd>{s.whack.longest_survival_ms ? formatTime(s.whack.longest_survival_ms) : "–"}</dd>
            </div>
          </dl>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Mode</th>
                  <th scope="col">Rounds</th>
                  <th scope="col">Best</th>
                  <th scope="col">Average</th>
                </tr>
              </thead>
              <tbody>
                {wamBoards.map((b) => (
                  <tr key={b.level}>
                    <th scope="row">{boardLabel("whack-a-mole", b.level)}</th>
                    <td className="num">{b.rounds}</td>
                    <td className="num">{fmt(b.best)}</td>
                    <td className="num">{fmt(b.average)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </GameCard>

        <GameCard id="2048" played={s.g2048.games > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Games</dt>
              <dd>{fmt(s.g2048.games)}</dd>
            </div>
            <div>
              <dt>Biggest tile</dt>
              <dd>{s.g2048.best_tile ? fmt(s.g2048.best_tile) : "–"}</dd>
            </div>
            <div>
              <dt>Reached 2048</dt>
              <dd>{fmt(s.g2048.reached_2048)}</dd>
            </div>
            <div>
              <dt>Total moves</dt>
              <dd>{fmt(s.g2048.moves ?? 0)}</dd>
            </div>
          </dl>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Mode</th>
                  <th scope="col">Games</th>
                  <th scope="col">Best</th>
                  <th scope="col">Average</th>
                </tr>
              </thead>
              <tbody>
                {boards2048.map((b) => (
                  <tr key={b.level}>
                    <th scope="row">{boardLabel("2048", b.level)}</th>
                    <td className="num">{b.rounds}</td>
                    <td className="num">{fmt(b.best)}</td>
                    <td className="num">{fmt(b.average)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </GameCard>

        <GameCard id="chess" played={s.chess.levels.length > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Games vs Zero-Bot</dt>
              <dd>{fmt(s.chess.levels.reduce((n, r) => n + r.played, 0))}</dd>
            </div>
            <div>
              <dt>Wins</dt>
              <dd>{fmt(s.chess.levels.reduce((n, r) => n + r.won, 0))}</dd>
            </div>
          </dl>
          <LevelTable rows={s.chess.levels} withDraws />
        </GameCard>

        <GameCard id="checkers" played={s.checkers.levels.length > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Games vs Zero-Bot</dt>
              <dd>{fmt(s.checkers.levels.reduce((n, r) => n + r.played, 0))}</dd>
            </div>
            <div>
              <dt>Wins</dt>
              <dd>{fmt(s.checkers.levels.reduce((n, r) => n + r.won, 0))}</dd>
            </div>
          </dl>
          <LevelTable rows={s.checkers.levels} withDraws />
        </GameCard>

        <GameCard id="sonar" played={s.sonar.levels.length > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Games vs Zero-Bot</dt>
              <dd>{fmt(s.sonar.levels.reduce((n, r) => n + r.played, 0))}</dd>
            </div>
            <div>
              <dt>Flawless wins</dt>
              <dd>{fmt(s.sonar.flawless)}</dd>
            </div>
          </dl>
          <LevelTable rows={s.sonar.levels} withDraws={false} />
        </GameCard>

        <GameCard id="snake-signal" played={s.snake.runs > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Runs</dt>
              <dd>{fmt(s.snake.runs)}</dd>
            </div>
            <div>
              <dt>Longest snake</dt>
              <dd>{s.snake.longest ?? "–"}</dd>
            </div>
            <div>
              <dt>Packets eaten</dt>
              <dd>{fmt(s.snake.packets ?? 0)}</dd>
            </div>
            <div>
              <dt>Power-ups</dt>
              <dd>{fmt(s.snake.powers ?? 0)}</dd>
            </div>
            <div>
              <dt>×5 combo runs</dt>
              <dd>{fmt(s.snake.combo5_runs)}</dd>
            </div>
            <div>
              <dt>Glitch bugs eaten</dt>
              <dd>{fmt(s.snake.bugs_eaten ?? 0)}</dd>
            </div>
          </dl>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Mode</th>
                  <th scope="col">Runs</th>
                  <th scope="col">Best</th>
                  <th scope="col">Average</th>
                </tr>
              </thead>
              <tbody>
                {snakeBoards.map((b) => (
                  <tr key={b.level}>
                    <th scope="row">{boardLabel("snake-signal", b.level)}</th>
                    <td className="num">{b.rounds}</td>
                    <td className="num">{fmt(b.best)}</td>
                    <td className="num">{fmt(b.average)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </GameCard>

        <GameCard id="brick-breaker" played={s.brick.runs > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Runs</dt>
              <dd>{fmt(s.brick.runs)}</dd>
            </div>
            <div>
              <dt>Bricks broken</dt>
              <dd>{fmt(s.brick.bricks ?? 0)}</dd>
            </div>
            <div>
              <dt>Levels cleared</dt>
              <dd>{s.brick.levels_cleared} of 24</dd>
            </div>
            <div>
              <dt>Stars</dt>
              <dd>{s.brick.stars ?? 0} of 72</dd>
            </div>
            <div>
              <dt>Best Endless wave</dt>
              <dd>{s.brick.best_wave ?? "–"}</dd>
            </div>
            <div>
              <dt>Biggest chain</dt>
              <dd>{s.brick.best_chain || "–"}</dd>
            </div>
          </dl>
          {brickBoards.length > 0 && (
            <div className="board-table-wrap">
              <table className="board-table stats-table">
                <thead>
                  <tr>
                    <th scope="col">Mode</th>
                    <th scope="col">Runs</th>
                    <th scope="col">Best</th>
                    <th scope="col">Average</th>
                  </tr>
                </thead>
                <tbody>
                  {brickBoards.map((b) => (
                    <tr key={b.level}>
                      <th scope="row">{boardLabel("brick-breaker", b.level)}</th>
                      <td className="num">{b.rounds}</td>
                      <td className="num">{fmt(b.best)}</td>
                      <td className="num">{fmt(b.average)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </GameCard>

        <GameCard id="signal-flap" played={s.flap.runs > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Runs</dt>
              <dd>{fmt(s.flap.runs)}</dd>
            </div>
            <div>
              <dt>Gaps passed</dt>
              <dd>{fmt(s.flap.gaps ?? 0)}</dd>
            </div>
            <div>
              <dt>Signal bars</dt>
              <dd>{fmt(s.flap.bars ?? 0)}</dd>
            </div>
            <div>
              <dt>Most gaps in a run</dt>
              <dd>{s.flap.best_gaps ?? "–"}</dd>
            </div>
          </dl>
          {flapBoards.length > 0 && (
            <div className="board-table-wrap">
              <table className="board-table stats-table">
                <thead>
                  <tr>
                    <th scope="col">Mode</th>
                    <th scope="col">Runs</th>
                    <th scope="col">Best</th>
                    <th scope="col">Average</th>
                  </tr>
                </thead>
                <tbody>
                  {flapBoards.map((b) => (
                    <tr key={b.level}>
                      <th scope="row">{boardLabel("signal-flap", b.level)}</th>
                      <td className="num">{b.rounds}</td>
                      <td className="num">{fmt(b.best)}</td>
                      <td className="num">{fmt(b.average)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </GameCard>

        <GameCard id="echo-rally" played={s.rally.matches > 0 || s.rally.online_played > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Matches vs Zero-Bot</dt>
              <dd>{fmt(s.rally.matches)}</dd>
            </div>
            <div>
              <dt>Wins</dt>
              <dd>{fmt(s.rally.wins)}</dd>
            </div>
            <div>
              <dt>Longest rally (returns)</dt>
              <dd>{s.rally.longest_rally ?? "–"}</dd>
            </div>
            <div>
              <dt>Returns</dt>
              <dd>{fmt(s.rally.returns ?? 0)}</dd>
            </div>
            <div>
              <dt>Powers fired</dt>
              <dd>{fmt(s.rally.powers ?? 0)}</dd>
            </div>
            <div>
              <dt>Shutouts</dt>
              <dd>{fmt(s.rally.shutouts)}</dd>
            </div>
            <div>
              <dt>Online series won</dt>
              <dd>
                {s.rally.online_won} / {s.rally.online_played}
              </dd>
            </div>
          </dl>
          <LevelTable rows={s.rally.levels} withDraws={false} />
        </GameCard>

        <GameCard id="pixel-picross" played={s.picross.sizes.length > 0 || s.picross.races > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Pictures solved</dt>
              <dd>{s.picross.pictures} of 40</dd>
            </div>
            <div>
              <dt>Stars</dt>
              <dd>{s.picross.stars ?? 0} of 120</dd>
            </div>
            <div>
              <dt>Random boards solved</dt>
              <dd>{fmt(s.picross.random_solved)}</dd>
            </div>
            <div>
              <dt>Race games won</dt>
              <dd>
                {s.picross.races_won} / {s.picross.races}
              </dd>
            </div>
            <div>
              <dt>Chaos races won</dt>
              <dd>{fmt(s.picross.chaos_won)}</dd>
            </div>
          </dl>
          {s.picross.sizes.length > 0 && (
            <div className="board-table-wrap">
              <table className="board-table stats-table">
                <thead>
                  <tr>
                    <th scope="col">Size</th>
                    <th scope="col">Puzzles</th>
                    <th scope="col">Solved</th>
                    <th scope="col">No mistakes</th>
                    <th scope="col">Best time</th>
                    <th scope="col">Best pts</th>
                  </tr>
                </thead>
                <tbody>
                  {s.picross.sizes.map((r) => {
                    const best = ppBoards.find((b) => b.level === PP_BOARD[r.size])?.best;
                    return (
                      <tr key={r.size}>
                        <th scope="row">
                          {r.size}×{r.size}
                        </th>
                        <td className="num">{r.played}</td>
                        <td className="num">{r.won}</td>
                        <td className="num">{r.clean}</td>
                        <td className="num">{r.best_time_ms != null ? formatClock(r.best_time_ms) : "–"}</td>
                        <td className="num">{best ? fmt(best) : "–"}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </GameCard>

        <GameCard id="block-drop" played={s.block.runs > 0 || s.block.versus_played > 0}>
          <dl className="wam-stats">
            <div>
              <dt>Endless runs</dt>
              <dd>{fmt(s.block.runs)}</dd>
            </div>
            <div>
              <dt>Best score</dt>
              <dd>{s.block.best_score != null ? fmt(s.block.best_score) : "–"}</dd>
            </div>
            <div>
              <dt>Highest level</dt>
              <dd>{s.block.best_level ?? "–"}</dd>
            </div>
            <div>
              <dt>Lines cleared</dt>
              <dd>{fmt(s.block.lines ?? 0)}</dd>
            </div>
            <div>
              <dt>Longest chain</dt>
              <dd>{s.block.best_chain && s.block.best_chain > 1 ? `×${s.block.best_chain}` : "–"}</dd>
            </div>
            <div>
              <dt>Versus games won</dt>
              <dd>
                {s.block.versus_won} / {s.block.versus_played}
              </dd>
            </div>
            <div>
              <dt>Junk rows sent</dt>
              <dd>{fmt(s.block.junk_sent ?? 0)}</dd>
            </div>
          </dl>
        </GameCard>

        <GameCard id="minefield" played={s.minefield.length > 0}>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Size</th>
                  <th scope="col">Games</th>
                  <th scope="col">Cleared</th>
                  <th scope="col">Best time</th>
                  <th scope="col">Best pts</th>
                  <th scope="col">Win rate</th>
                </tr>
              </thead>
              <tbody>
                {s.minefield.map((r) => {
                  const best = mfBoards.find((b) => b.level === MF_LEVEL[r.difficulty])?.best;
                  return (
                    <tr key={r.difficulty}>
                      <th scope="row">{DIFFICULTY_NAME[r.difficulty] ?? r.difficulty}</th>
                      <td className="num">{r.played}</td>
                      <td className="num">{r.won}</td>
                      <td className="num">{r.best_time_ms ? formatTime(r.best_time_ms) : "–"}</td>
                      <td className="num">{best ? fmt(best) : "–"}</td>
                      <td>
                        <RateBar won={r.won} played={r.played} label={DIFFICULTY_NAME[r.difficulty] ?? r.difficulty} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </GameCard>

        <GameCard id="sudoku" played={s.sudoku.length > 0}>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Level</th>
                  <th scope="col">Games</th>
                  <th scope="col">Solved</th>
                  <th scope="col">Best time</th>
                  <th scope="col">Best pts</th>
                  <th scope="col">Solve rate</th>
                </tr>
              </thead>
              <tbody>
                {s.sudoku.map((r) => {
                  const best = sdBoards.find((b) => b.level === SD_LEVEL[r.level])?.best;
                  return (
                    <tr key={r.level}>
                      <th scope="row">{DIFFICULTY_NAME[r.level] ?? r.level}</th>
                      <td className="num">{r.played}</td>
                      <td className="num">{r.won}</td>
                      <td className="num">{r.best_time_ms ? formatClock(r.best_time_ms) : "–"}</td>
                      <td className="num">{best ? fmt(best) : "–"}</td>
                      <td>
                        <RateBar won={r.won} played={r.played} label={`Sudoku ${DIFFICULTY_NAME[r.level] ?? r.level}`} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </GameCard>

        <GameCard id="memory-match" played={s.memory.length > 0}>
          <div className="board-table-wrap">
            <table className="board-table stats-table">
              <thead>
                <tr>
                  <th scope="col">Room</th>
                  <th scope="col">Games</th>
                  <th scope="col">Won</th>
                  <th scope="col">Draws</th>
                  <th scope="col">Best run</th>
                  <th scope="col">Powers used</th>
                  <th scope="col">Win rate</th>
                </tr>
              </thead>
              <tbody>
                {s.memory.map((r) => {
                  const name = `${r.mode === "chaos" ? "⚡ Chaos" : "🃏 Classic"} · ${MM_SIZE[r.size] ?? r.size}`;
                  return (
                    <tr key={`${r.mode}-${r.size}`}>
                      <th scope="row">{name}</th>
                      <td className="num">{r.played}</td>
                      <td className="num">{r.won}</td>
                      <td className="num">{r.drawn}</td>
                      <td className="num">{r.best_run ? `${r.best_run} pairs` : "–"}</td>
                      <td className="num">{r.mode === "chaos" ? r.powers : "–"}</td>
                      <td>
                        <RateBar won={r.won} played={r.played} label={`Memory Match ${name}`} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </GameCard>
      </div>
    </div>
  );
}
