//! Endgame drills (Step 10l): the list from his own analysed games, starting one against
//! full-strength Stockfish, and storing and scheduling each finished attempt once.

use crate::play::{
    LiveSlot, color_text, from_play, helper_off, parse_assist, parse_clock, parse_helpers, problem,
    state_of,
};
use crate::state::{AppState, local};
use coach_api::ApiError;
use coach_api::screens::{
    DrillCard, DrillList, DrillOutcome, DrillSlip, DrillStanding, DrillStart, DrillState,
    DrillView, PlayState,
};
use coach_core::assist::{AssistLevel, Helper};
use coach_core::details::Origin;
use coach_core::endgame_plan::{self, DrillMark, Ending, Standing, WentWrong, ended_standing};
use coach_core::endgames::{
    self, Attempt, DRILL_DEPTH, Drill, VerdictSource, after_attempt, endgame_of, is_due,
    judge_position, succeeds, table_verdict,
};
use coach_core::error::EngineError;
use coach_core::levels::Outcome;
use coach_core::model::{Color, Eval, Fen, GameId, Limits, ReviewItem, Strength};
use coach_core::play::{DrillGoal, DrillThen, End, LiveGame};
use coach_core::ports::Store;
use time::{Date, OffsetDateTime};

/// The level a drill is stored with; its replies do not use it.
const DRILL_LEVEL: u8 = 16;

fn store_failed(e: impl std::fmt::Display) -> ApiError {
    problem("store_failed", e.to_string())
}

/// The board ended the game, not a player or the clock.
fn on_the_board(end: Option<End>) -> bool {
    matches!(
        end,
        Some(
            End::Checkmate
                | End::Stalemate
                | End::Threefold
                | End::FiftyMove
                | End::InsufficientMaterial
        )
    )
}

/// How the position after `ply` half-moves stands for him, as far as the drill knows.
fn standing_at(game: &LiveGame, ply: usize) -> Option<Standing> {
    if ply == game.moves.len() && on_the_board(game.end()) {
        return game.my_outcome().map(ended_standing);
    }
    game.drill_log
        .iter()
        .find(|m| usize::try_from(m.ply) == Ok(ply))
        .map(|m| m.standing(game.my_color))
}

/// How it stands now. While the engine looks for its reply, how it stood before his move.
fn standing_now(game: &LiveGame) -> Option<Standing> {
    let now = game.moves.len();
    standing_at(game, now).or_else(|| standing_at(game, now.checked_sub(1)?))
}

/// What let the drill's result go, while it is gone (and for good once the drill is over).
fn slip_of(game: &LiveGame, target: Outcome) -> Option<WentWrong> {
    let end = game.end();
    let gone = match (end, game.my_outcome()) {
        (Some(_), Some(result)) => !succeeds(target, result),
        _ => standing_now(game).is_some_and(|s| !succeeds(target, s.outcome)),
    };
    if !gone {
        return None;
    }
    let ending = match end {
        Some(End::Stalemate) => Ending::Stalemate,
        Some(End::Threefold) => Ending::Repetition,
        Some(End::FiftyMove) => Ending::FiftyMoves,
        Some(End::InsufficientMaterial) => Ending::TooLittle,
        Some(End::Resignation) => Ending::Resigned,
        Some(End::Time) => Ending::Time,
        _ => Ending::Other,
    };
    endgame_plan::went_wrong(
        target,
        0,
        &game.positions(),
        &game.moves,
        game.my_color,
        |ply| standing_at(game, usize::try_from(ply).ok()?),
        |ply| game.drill_log.iter().find(|m| m.ply == ply)?.best.clone(),
        ending,
    )
}

/// The screen's view of a live drill.
pub(crate) fn drill_state(game: &LiveGame) -> Option<DrillState> {
    let drill = game.drill?;
    // the source stands with the verdict it belongs to, not after the full stop (Step 10bo)
    let source = drill.source.words();
    let goal = match drill.target {
        Outcome::Win => format!("The position was winning ({source}): win it."),
        Outcome::Draw => format!("The position was level ({source}): hold at least a draw."),
        Outcome::Loss => {
            format!("The position was losing ({source}): any result counts, so try to save more.")
        }
    };
    let outcome = drill.back_on.filter(|_| drill.recorded).and_then(|day| {
        let converted = succeeds(drill.target, game.my_outcome()?);
        let back = coach_core::dates::day_text(Date::from_julian_day(day).ok()?);
        let said = if converted {
            "You converted it."
        } else {
            "Not converted."
        };
        // a game stopped at the move limit says what decided it
        let limit = drill.decided.map_or_else(String::new, |_| {
            format!(
                " The move limit was decided by the {}.",
                drill.decided_by.words()
            )
        });
        Some(DrillOutcome {
            converted,
            text: if drill.practice {
                format!("{said}{limit} Practice. It still comes back on {back}.")
            } else {
                format!("{said}{limit} It comes back on {back}.")
            },
        })
    });
    let card = endgames::task_card(
        &game.fen(),
        game.my_color,
        drill.target,
        game.moves.len(),
        game.clock.is_some(),
    );
    let then = game.drill_then.as_ref();
    let over = game.end().is_some();
    let told = over || game.allows(Helper::Card);
    let now = standing_now(game).filter(|_| told && !over);
    let at = game.moves.len();
    Some(DrillState {
        headline: endgame_plan::headline(drill.target).to_owned(),
        from: then.and_then(|t| t.from.clone()),
        balance: endgame_plan::balance_words(&game.fen(), game.my_color).unwrap_or_default(),
        wrong: then
            .and_then(|t| t.wrong.as_ref())
            .map(|w| w.said(over).into()),
        plan: if told && !over {
            let engine = game
                .drill_log
                .iter()
                .find(|m| usize::try_from(m.ply) == Ok(at));
            let worth = now.map_or(drill.target, |s| s.outcome);
            endgame_plan::plan(&game.fen(), game.my_color, worth, engine)
                .into_iter()
                .map(Into::into)
                .collect()
        } else {
            Vec::new()
        },
        standing: now.map(|s| DrillStanding {
            words: endgame_plan::standing_words(drill.target, s.outcome).to_owned(),
            chance: (!s.exact).then(|| coach_core::plain::percent(s.chance)),
            holds: succeeds(drill.target, s.outcome),
        }),
        slip: slip_of(game, drill.target)
            .filter(|_| told)
            .map(|w| DrillSlip {
                said: w.said(over).into(),
                again: !over && w.uci.is_some() && game.allows(Helper::Undo),
            }),
        game_id: drill.game.0,
        ply: drill.ply,
        goal,
        outcome,
        card: DrillCard {
            side: card.side,
            white: card.white,
            black: card.black,
            moves: card.moves,
            ends: card.ends,
            converted: card.converted,
            then: then.and_then(|t| t.story.clone()),
        },
        last_move: then.and_then(|t| t.before.clone()),
    })
}

impl AppState {
    /// The drill of one game with its opening family: `Ok(None)` when it has no endgame,
    /// `Err(())` inside when the endgame is there but not analysed yet.
    async fn drill_of(&self, id: GameId) -> Result<Option<Result<(Drill, String), ()>>, ApiError> {
        let game = self.store.game(&local(), id).await.map_err(store_failed)?;
        if game.details.origin != Origin::Own {
            return Ok(None);
        }
        let Some(endgame) = endgame_of(id, &game) else {
            return Ok(None);
        };
        let evals = self.store.ply_evals(id).await.map_err(store_failed)?;
        let Some(at) = evals.iter().find(|e| e.ply == endgame.ply) else {
            return Ok(Some(Err(())));
        };
        // the tables' exact result when they settle the position, else the saved score
        let table = self.tables.result(&endgame.fen).await;
        let (verdict, source) = judge_position(&endgame.fen, endgame.me, at.eval, table);
        let family = game.details.opening_family.unwrap_or_default();
        Ok(Some(Ok((
            Drill {
                endgame,
                verdict,
                source,
            },
            family,
        ))))
    }

    /// What a drill stopped at its move limit is worth to `me`: the tables when they settle the
    /// position, else one full-strength search.
    pub async fn drill_cap_verdict(
        &self,
        positions: &[Fen],
        moves: &[String],
        me: Color,
    ) -> Result<(Outcome, VerdictSource), ApiError> {
        let Some(fen) = positions.last() else {
            return Err(problem("no_game", "There is no position to judge."));
        };
        if let Some(outcome) = self
            .tables
            .result(fen)
            .await
            .and_then(|result| table_verdict(fen, me, result))
        {
            return Ok((outcome, VerdictSource::Tablebase));
        }
        let found = self.drill_search(positions, moves).await.map_err(|e| {
            problem(
                "engine_failed",
                crate::engine::friendly_problem(&self.engine_program, true, Some(&e.to_string())),
            )
        })?;
        let eval: Eval = found
            .lines
            .first()
            .map(|l| l.eval.to_white_view(fen.white_to_move()))
            .ok_or_else(|| problem("engine_failed", "The engine gave no score."))?;
        Ok(judge_position(fen, me, eval, None))
    }

    /// The drills of his analysed games, with what is due today.
    pub async fn drills_list(&self) -> Result<DrillList, ApiError> {
        let user = local();
        let ids = self.store.game_ids(&user).await.map_err(store_failed)?;
        let mut drills = Vec::new();
        let mut waiting = 0;
        let mut families = std::collections::HashMap::new();
        for id in ids {
            match self.drill_of(id).await? {
                Some(Ok((drill, family))) => {
                    families.insert(id, family);
                    drills.push(drill);
                }
                Some(Err(())) => waiting += 1,
                None => {}
            }
        }
        endgames::order(&mut drills);
        let reviews = self
            .store
            .endgame_reviews(&user)
            .await
            .map_err(store_failed)?;
        let attempts = self
            .store
            .endgame_attempts(&user)
            .await
            .map_err(store_failed)?;
        let today = self.today();
        let drills: Vec<DrillView> = drills
            .into_iter()
            .map(|d| {
                let (id, ply) = (d.endgame.game, d.endgame.ply);
                let review = reviews.iter().find(|r| r.game == id && r.ply == ply);
                let tried: Vec<&Attempt> = attempts
                    .iter()
                    .filter(|a| a.game == id && a.ply == ply)
                    .collect();
                let last = tried.last();
                let state = match last {
                    None => "new",
                    Some(a) if succeeds(d.verdict, a.result) => "solved",
                    Some(_) => "wrong",
                };
                DrillView {
                    opponent: d.endgame.opponent.clone(),
                    opening: families.get(&id).cloned().unwrap_or_default(),
                    fen: d.endgame.fen.0.clone(),
                    move_number: d.endgame.move_number,
                    state: state.to_owned(),
                    last_at: last.map(|a| a.played_at.unix_timestamp()),
                    game_id: id.0,
                    ply,
                    text: d.words(),
                    date: d.endgame.played_at.date().to_string(),
                    color: color_text(d.endgame.me).to_owned(),
                    spoiled: d.spoiled(),
                    due: is_due(d.spoiled(), review, today),
                    due_on: review.map(|r| r.due.to_string()),
                    tries: u32::try_from(tried.len()).unwrap_or(u32::MAX),
                    converted: u32::try_from(
                        tried
                            .iter()
                            .filter(|a| succeeds(d.verdict, a.result))
                            .count(),
                    )
                    .unwrap_or(u32::MAX),
                }
            })
            .collect();
        Ok(DrillList {
            due: u32::try_from(drills.iter().filter(|d| d.due).count()).unwrap_or(u32::MAX),
            drills,
            waiting,
        })
    }

    /// Starts a drill as the live game. The level and clock chosen here are not remembered for
    /// ordinary games.
    pub async fn drill_start(&self, start: &DrillStart) -> Result<PlayState, ApiError> {
        let found = self.drill_of(GameId(start.game_id)).await?;
        let drill = match found {
            Some(Ok((drill, _))) if drill.endgame.ply == start.ply => drill,
            _ => {
                return Err(problem(
                    "no_drill",
                    "That game has no analysed endgame at that move.",
                ));
            }
        };
        let assist = parse_assist(start.assist.as_deref().unwrap_or("none"))?;
        let custom = AssistLevel::Custom.helpers(&parse_helpers(&start.custom)?);
        let timed = parse_clock(start.clock.as_deref().unwrap_or("unlimited"))?;
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        if slot.game.is_some() {
            return Err(problem(
                "game_in_progress",
                "Finish, save or discard the game you are playing first.",
            ));
        }
        let mut game = LiveGame::new(&drill.endgame.fen.0, drill.endgame.me, DRILL_LEVEL, assist)
            .map_err(|e| problem("bad_position", e.to_string()))?;
        if assist == AssistLevel::Custom {
            game.custom = custom;
        }
        // what the game it comes from did there, for the card and the mark on the board
        let source = self
            .store
            .game(&local(), drill.endgame.game)
            .await
            .map_err(store_failed)?;
        let evals = self
            .store
            .ply_evals(drill.endgame.game)
            .await
            .map_err(store_failed)?;
        game.drill_then = Some(DrillThen {
            before: (drill.endgame.ply as usize)
                .checked_sub(1)
                .and_then(|p| source.plies.get(p))
                .map(|p| p.uci.clone()),
            story: endgames::played_then(&source, drill.endgame.ply, drill.endgame.me),
            from: Some(format!(
                "vs {}, {}",
                drill.endgame.opponent,
                coach_core::dates::day_text(drill.endgame.played_at.date())
            )),
            wrong: endgame_plan::went_wrong_in(
                &source,
                &evals,
                drill.endgame.ply,
                drill.endgame.me,
                drill.verdict,
            ),
        });
        // the first position was searched when the game was analysed
        if let Some(row) = evals.iter().find(|e| e.ply == drill.endgame.ply) {
            game.note_drill(vec![DrillMark {
                ply: 0,
                eval: row.eval,
                best: row.best_uci.clone(),
                table: self.table_for(&drill.endgame.fen, drill.endgame.me).await,
            }]);
        }
        game.drill = Some(DrillGoal {
            game: drill.endgame.game,
            ply: drill.endgame.ply,
            target: drill.verdict,
            source: drill.source,
            decided_by: VerdictSource::Estimate,
            decided: None,
            recorded: false,
            back_on: None,
            practice: false,
        });
        if let Some((base, increment)) = timed {
            game.set_clock(base, increment);
            game.resume(self.now_ms())
                .map_err(|e| problem("game_over", e.to_string()))?;
        }
        let (moved, trouble) = self.engine_reply(&mut game).await;
        self.persist_live(Some(&game)).await?;
        slot.insight = None;
        slot.game = Some(game);
        self.settle_drill(&mut slot).await?;
        let game = slot
            .game
            .as_ref()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        Ok(state_of(game, trouble, moved, None))
    }

    /// One full-strength search at the drill's depth.
    async fn drill_search(
        &self,
        positions: &[Fen],
        moves: &[String],
    ) -> Result<coach_core::model::Analysis, EngineError> {
        let limits = Limits {
            depth: DRILL_DEPTH,
            multipv: 1,
            strength: Strength::Full,
            nodes: None,
        };
        coach_core::history::search(&self.engine, positions, moves, limits).await
    }

    /// The tables' result of a position as he sees it; `None` without the files.
    async fn table_for(&self, fen: &Fen, me: Color) -> Option<Outcome> {
        let result = self.tables.result(fen).await?;
        Some(endgame_plan::table_standing(fen, me, result))
    }

    /// The drill opponent's move, and what the same search says of the position it was asked in
    /// and of the one its move leads to (Step 10bs).
    pub(crate) async fn drill_move(
        &self,
        positions: &[Fen],
        moves: &[String],
        me: Color,
    ) -> Result<Option<(String, Vec<DrillMark>)>, EngineError> {
        let found = self.drill_search(positions, moves).await?;
        let (Some(line), Some(fen), Ok(ply)) = (
            found.lines.first(),
            positions.last(),
            u32::try_from(moves.len()),
        ) else {
            return Ok(None);
        };
        let Some(reply) = line.pv.first().cloned() else {
            return Ok(None);
        };
        let eval = line.eval.to_white_view(fen.white_to_move());
        let mut marks = vec![DrillMark {
            ply,
            eval,
            best: Some(reply.clone()),
            table: self.table_for(fen, me).await,
        }];
        if let Some(next) = fen.after_uci(&reply) {
            marks.push(DrillMark {
                ply: ply + 1,
                eval,
                best: line.pv.get(1).cloned(),
                table: self.table_for(&next, me).await,
            });
        }
        Ok(Some((reply, marks)))
    }

    /// Goes back to just before the move that let the drill's result go, to try it again.
    pub async fn drill_back(&self) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        self.settle_clock(&mut slot).await?;
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        if !game.allows(Helper::Undo) {
            return Err(helper_off(game, Helper::Undo));
        }
        let to = game
            .drill
            .and_then(|d| slip_of(game, d.target))
            .filter(|w| w.uci.is_some())
            .and_then(|w| usize::try_from(w.ply).ok())
            .ok_or_else(|| problem("no_slip", "There is no move to try again."))?;
        game.back_to(to).map_err(|e| from_play(&e))?;
        self.stop_reply();
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// Decides a drill that reached the move limit, then stores and schedules a finished attempt,
    /// once. Does nothing for any other game.
    pub(crate) async fn settle_drill(&self, slot: &mut LiveSlot) -> Result<(), ApiError> {
        let Some(mut game) = slot.game.clone() else {
            return Ok(());
        };
        if game.drill.is_none_or(|d| d.recorded) {
            return Ok(());
        }
        if game.needs_verdict() {
            let (outcome, by) = self
                .drill_cap_verdict(&game.positions(), &game.moves, game.my_color)
                .await?;
            game.decide(outcome, by);
            let now = self.now_ms();
            game.stop_clock(now);
        }
        let (Some(mut drill), Some(result)) = (game.drill, game.my_outcome()) else {
            return Ok(());
        };
        let user = local();
        let previous: Option<ReviewItem> = self
            .store
            .endgame_reviews(&user)
            .await
            .map_err(store_failed)?
            .into_iter()
            .find(|r| r.game == drill.game && r.ply == drill.ply);
        // a drill that is not due is practice, as a puzzle is: the attempt is kept and the date stays
        let waiting = previous.filter(|r| r.due > self.today());
        let next = after_attempt(
            previous,
            drill.game,
            drill.ply,
            succeeds(drill.target, result),
            self.today(),
        );
        self.store
            .save_endgame_attempt(
                &user,
                &Attempt {
                    game: drill.game,
                    ply: drill.ply,
                    result,
                    moves: game.moves.clone(),
                    played_at: OffsetDateTime::now_utc(),
                },
            )
            .await
            .map_err(store_failed)?;
        if waiting.is_none() {
            self.store
                .save_endgame_review(&user, next)
                .await
                .map_err(store_failed)?;
        }
        drill.recorded = true;
        drill.practice = waiting.is_some();
        drill.back_on = Some(waiting.map_or(next.due, |r| r.due).to_julian_day());
        game.drill = Some(drill);
        self.persist_live(Some(&game)).await?;
        slot.game = Some(game);
        Ok(())
    }
}
