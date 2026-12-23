/** LilyFrame pages in Java; {@code java.desktop} is needed by {@link lilyframe.LilyFramePanel} alone. */
module lilyframe {
    requires static transitive java.desktop;

    exports lilyframe;
}
