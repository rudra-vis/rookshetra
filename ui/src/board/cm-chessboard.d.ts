// cm-chessboard ships plain JavaScript without types; this declares only what the wrapper uses.
declare module 'cm-chessboard' {
  export const COLOR: { white: 'w'; black: 'b' };
  export const INPUT_EVENT_TYPE: {
    moveInputStarted: string;
    validateMoveInput: string;
    moveInputFinished: string;
    moveInputCanceled: string;
    movingOverSquare: string;
  };
  export interface MoveInputEvent {
    type: string;
    squareFrom: string;
    squareTo?: string;
  }
  export class Chessboard {
    constructor(context: HTMLElement, props?: Record<string, unknown>);
    setPosition(fen: string, animated?: boolean): Promise<void>;
    setOrientation(color: 'w' | 'b', animated?: boolean): Promise<void>;
    enableMoveInput(handler: (event: MoveInputEvent) => boolean | undefined, color?: 'w' | 'b'): void;
    disableMoveInput(): void;
    cancelMoveInput(): void;
    addMarker(type: unknown, square: string): void;
    removeMarkers(type?: unknown, square?: string): void;
    addArrow(type: unknown, from: string, to: string): void;
    removeArrows(type?: unknown, from?: string, to?: string): void;
    addExtension(extension: unknown, props?: Record<string, unknown>): void;
    showPromotionDialog(square: string, color: 'w' | 'b', answer: (result: { type: string; piece?: string; square?: string }) => void): void;
    destroy(): void;
  }
}

declare module 'cm-chessboard/src/extensions/markers/Markers.js' {
  export const MARKER_TYPE: { frame: unknown; framePrimary: unknown; dot: unknown; circle: unknown };
  export const Markers: new (...args: never[]) => unknown;
}

declare module 'cm-chessboard/src/extensions/arrows/Arrows.js' {
  export const ARROW_TYPE: { default: unknown };
  export const Arrows: new (...args: never[]) => unknown;
}

declare module 'cm-chessboard/src/extensions/promotion-dialog/PromotionDialog.js' {
  export const PROMOTION_DIALOG_RESULT_TYPE: { pieceSelected: string; canceled: string };
  export class PromotionDialog {
    constructor(chessboard: unknown, props?: Record<string, unknown>);
    /** The board the extension belongs to (only what the wrapper reads). */
    chessboard: { view: { squareWidth: number; squareHeight: number } };
    /** True when the picker opens upward (set by `redrawDialog`). */
    turned: boolean;
    promotionDialogGroup: SVGGElement;
    redrawDialog(): void;
  }
}
