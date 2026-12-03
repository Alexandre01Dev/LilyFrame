'use strict';
// A tree's history in scalpel (tools/scalpel-ui.cjs): the points of its last samples, oldest first, kept in memory up
// to a fixed capacity, the oldest dropped first. Memory stays bounded however long the window runs: 60 points a pane
// (two minutes at auto's default, every 2 s), each a few kilobytes.
//
// Everything else in scalpel goes through these four functions, never through the value itself, so that a paged list
// (frogpkg `paged-list`: the most recent points in memory, the older ones in an append-only log on disk, read back in
// blocks when the user goes back) can take this one's place without touching the rest of scalpel:
//
//   empty()                  a history with no point;
//   added(history, point)    the history with `point` after the others (`point.at`: ms since the epoch, not before the
//                            last point's); a new value, the one given left as it was (the UI's state is a value);
//   points(history)          its points held in memory, oldest first: an array the caller does not change;
//   size(history)            how many points it holds in memory.
//
// Here a history is an array of at most CAPACITY points. A paged one keeps the same calls, gives `points` the window it
// has in memory and adds its own for going back (outside this interface).

/** The points a history keeps in memory. */
const CAPACITY = 60;

const empty = () => [];

function added(history, point, capacity = CAPACITY) {
  const kept = history.length >= capacity ? history.slice(history.length - capacity + 1) : history.slice();
  kept.push(point);
  return kept;
}

const points = (history) => history;

const size = (history) => history.length;

module.exports = { CAPACITY, empty, added, points, size };
