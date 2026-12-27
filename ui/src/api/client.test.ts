import { describe, expect, it } from 'vitest';
import { ApiFailure, toFailure } from './client';

describe('toFailure', () => {
  it('keeps an ApiFailure as it is', () => {
    const failure = new ApiFailure({ code: 'x', message: 'y' });
    expect(toFailure(failure)).toBe(failure);
  });

  it('reads the error object the Rust side sends', () => {
    const failure = toFailure({ code: 'user_not_found', message: 'Lichess has no player called ghost.' });
    expect(failure).toBeInstanceOf(ApiFailure);
    expect(failure.error).toEqual({ code: 'user_not_found', message: 'Lichess has no player called ghost.' });
    expect(failure.message).toBe('Lichess has no player called ghost.');
    expect(failure.name).toBe('ApiFailure');
  });

  it('wraps an Error, a string and any other value as an unknown failure', () => {
    expect(toFailure(new Error('boom')).error).toEqual({ code: 'unknown', message: 'boom' });
    expect(toFailure('plain text').error).toEqual({ code: 'unknown', message: 'plain text' });
    expect(toFailure(42).error.message).toBe('42');
    expect(toFailure(null).error.code).toBe('unknown');
  });

  it('does not take an object with the wrong field types for an ApiError', () => {
    expect(toFailure({ code: 1, message: 'x' }).error.code).toBe('unknown');
    expect(toFailure({ code: 'a' }).error.code).toBe('unknown');
  });
});
