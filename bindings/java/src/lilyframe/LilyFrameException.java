package lilyframe;

/** A call the library refused; the message is the library's own sentence. */
public final class LilyFrameException extends RuntimeException {
    private static final long serialVersionUID = 1;

    /** What the numbers of {@code lilyframe_embed.h} say, in their order. */
    public enum Status {
        OK, INVALID_ARGUMENT, BUFFER_TOO_SMALL, NOTHING, TIMEOUT, INVALID_VIEW, UNSUPPORTED, LOAD_FAILED, PANIC, TOO_MANY,
        ABI_MISMATCH, ALREADY_SET, WRONG_THREAD, BUSY, CALL_FAILED, UNKNOWN;

        static Status of(int number) {
            return number >= 0 && number < UNKNOWN.ordinal() ? values()[number] : UNKNOWN;
        }
    }

    private final Status status;

    LilyFrameException(Status status, String message) {
        super(status + ": " + message);
        this.status = status;
    }

    public Status status() {
        return status;
    }
}
