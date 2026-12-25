/*
 * check_site.h: sites of one page on 127.0.0.1, for the checks in C, C++ and Objective-C++: this folder's, ../engine's and
 * ../unreal's. Their page is red, and green once it is clicked. It asks for /clicked then, and for /given when it finds
 * something of the program's. To include in one source file. POSIX.
 */
#ifndef CHECK_SITE_H
#define CHECK_SITE_H

#include <netinet/in.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static pthread_mutex_t site_lock = PTHREAD_MUTEX_INITIALIZER;
static char site_asked[4096] = " "; /* the paths they were asked for, a space after each */
static const char *site_page =
    "<!doctype html><title>Shop</title><body style=\"margin:0;background:rgb(200,0,0)\" onclick=\"fetch('/clicked');"
    "document.body.style.background = 'rgb(0,200,0)'\"><script>window.lilyframe && fetch('/given')</script>";

/* path: "/given". */
static int site_was_asked(const char *path) {
    char wanted[64];
    snprintf(wanted, sizeof wanted, " %s ", path);
    pthread_mutex_lock(&site_lock);
    const int asked = strstr(site_asked, wanted) != NULL;
    pthread_mutex_unlock(&site_lock);
    return asked;
}

static void *site_serve(void *given) {
    for (;;) {
        const int visitor = accept((int)(intptr_t)given, NULL, NULL);
        if (visitor < 0) return NULL;
        char request[8192] = "", path[256] = "", head[128];
        size_t length = 0;
        while (length < sizeof request - 1 && !strstr(request, "\r\n\r\n")) {
            const ssize_t n = read(visitor, request + length, sizeof request - 1 - length);
            if (n <= 0) break;
            request[length += (size_t)n] = 0;
        }
        if (sscanf(request, "GET %255s", path) == 1) {
            pthread_mutex_lock(&site_lock);
            const size_t used = strlen(site_asked);
            snprintf(site_asked + used, sizeof site_asked - used, "%s ", path);
            pthread_mutex_unlock(&site_lock);
            const int n = snprintf(head, sizeof head, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
                                   strlen(site_page));
            if (write(visitor, head, (size_t)n) == n && write(visitor, site_page, strlen(site_page)) < 0) perror("the site of the check");
        }
        close(visitor);
    }
}

/* Opens a site, eight at most, for as long as the program runs: the address of its page, "HTTP://127.0.0.1:...". */
static const char *site_open(void) {
    static char addresses[8][64];
    static int count;
    char *const address = addresses[count++ % 8];
    struct sockaddr_in here;
    socklen_t size = sizeof here;
    pthread_t thread;
    memset(&here, 0, sizeof here);
    here.sin_family = AF_INET;
    here.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    signal(SIGPIPE, SIG_IGN); /* a visitor may leave before its answer */
    const int listener = socket(AF_INET, SOCK_STREAM, 0);
    if (bind(listener, (struct sockaddr *)&here, size) || listen(listener, 16) || getsockname(listener, (struct sockaddr *)&here, &size) ||
        pthread_create(&thread, NULL, site_serve, (void *)(intptr_t)listener)) {
        perror("a server on 127.0.0.1");
        return "";
    }
    pthread_detach(thread);
    snprintf(address, sizeof addresses[0], "HTTP://127.0.0.1:%d/shop?q=%%C3%%A9#top", ntohs(here.sin_port));
    return address;
}

#endif
