import game2048 from "../games/2048";
import brickBreaker from "../games/brick-breaker";
import checkersGame from "../games/checkers";
import chess from "../games/chess";
import sonarGame from "../games/sonar";
import snakeSignal from "../games/snake-signal";
import signalFlap from "../games/signal-flap";
import echoRally from "../games/echo-rally";
import pixelPicross from "../games/pixel-picross";
import blockDrop from "../games/block-drop";
import sudokuGame from "../games/sudoku";
import memoryMatchGame from "../games/memory-match";
import slingSquad from "../games/sling-squad";
import connectFour from "../games/connect-four";
import minefield from "../games/minefield";
import ticTacToe from "../games/tic-tac-toe";
import whackAMole from "../games/whack-a-mole";
import { UPCOMING } from "../games/upcoming";
import type { GameModule } from "./types";

/** All games on the platform, in hub display order. */
export const GAMES: GameModule[] = [slingSquad, connectFour, ticTacToe, whackAMole, minefield, game2048, chess, sonarGame, snakeSignal, checkersGame, sudokuGame, memoryMatchGame, brickBreaker, signalFlap, echoRally, pixelPicross, blockDrop, ...UPCOMING];

export function findGame(id: string | undefined): GameModule | undefined {
  return GAMES.find((g) => g.meta.id === id);
}

export const LIVE_GAMES = GAMES.filter((g) => g.meta.status === "live" && g.Play);
