/*
 * r4l-login : petite fenetre WebKitGTK pour se connecter a Roblox et exporter
 * les cookies de session vers le fichier attendu par r4l (R4L_COOKIE_FILE).
 *
 * Usage : r4l-login [sortie=/tmp/r4l/cookies]
 *
 * Aucun identifiant n'est intercepte par l'outil : l'utilisateur se connecte
 * dans la page officielle roblox.com affichee par WebKit, puis l'outil lit le
 * cookie de session dans le gestionnaire de cookies de WebKit et l'ecrit
 * (chmod 600). Quitter la fenetre avant connexion annule l'ecriture.
 */
#include <gtk/gtk.h>
#include <webkit2/webkit2.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

static const char *g_out = "/tmp/r4l/cookies";
static GtkWidget *g_win = NULL;
static WebKitCookieManager *g_mgr = NULL;
static gboolean g_saved = FALSE;

static gboolean save_cookies(gpointer data)
{
    GList *cookies = (GList *)data;
    GString *s = g_string_new(NULL);
    int n = 0;
    for (GList *l = cookies; l; l = l->next) {
        SoupCookie *c = (SoupCookie *)l->data;
        const char *name = soup_cookie_get_name(c);
        const char *value = soup_cookie_get_value(c);
        if (!name || !value)
            continue;
        if (s->len)
            g_string_append(s, "; ");
        g_string_append_printf(s, "%s=%s", name, value);
        n++;
    }
    if (n > 0) {
        FILE *f = fopen(g_out, "wb");
        if (f) {
            fwrite(s->str, 1, s->len, f);
            fputc('\n', f);
            fclose(f);
            chmod(g_out, 0600);
            g_saved = TRUE;
            fprintf(stderr, "[r4l-login] %d cookies exportes vers %s\n", n, g_out);
        }
    }
    g_string_free(s, TRUE);
    g_list_free_full(cookies, (GDestroyNotify)soup_cookie_free);
    if (g_saved && g_win)
        gtk_widget_destroy(g_win);
    return G_SOURCE_REMOVE;
}

static void on_cookies(GObject *source, GAsyncResult *res, gpointer data)
{
    (void)source; (void)data;
    GError *err = NULL;
    GList *cookies = webkit_cookie_manager_get_cookies_finish(g_mgr, res, &err);
    if (err) {
        g_error_free(err);
        return;
    }
    gboolean has = FALSE;
    for (GList *l = cookies; l; l = l->next) {
        SoupCookie *c = (SoupCookie *)l->data;
        const char *name = soup_cookie_get_name(c);
        const char *value = soup_cookie_get_value(c);
        if (name && value && *value &&
            (strcmp(name, ".ROBLOSECURITY") == 0 || strcmp(name, "ROBLOSECURITY") == 0)) {
            has = TRUE;
            break;
        }
    }
    if (has)
        save_cookies(cookies);
    else
        g_list_free_full(cookies, (GDestroyNotify)soup_cookie_free);
}

static gboolean poll_cookies(gpointer data)
{
    (void)data;
    if (!g_saved && g_mgr)
        webkit_cookie_manager_get_cookies(g_mgr, "https://www.roblox.com/", NULL, on_cookies, NULL);
    return G_SOURCE_CONTINUE;
}

static gboolean on_decide_policy(WebKitWebView *view, WebKitPolicyDecision *decision,
                                 WebKitPolicyDecisionType type, gpointer data)
{
    (void)view; (void)data;
    if (type == WEBKIT_POLICY_DECISION_TYPE_NAVIGATION_ACTION) {
        WebKitNavigationAction *act = webkit_navigation_policy_decision_get_navigation_action(
            WEBKIT_NAVIGATION_POLICY_DECISION(decision));
        WebKitURIRequest *req = webkit_navigation_action_get_request(act);
        const char *uri = webkit_uri_request_get_uri(req);
        if (uri && strncmp(uri, "http://", 7) == 0) {
            webkit_policy_decision_ignore(decision);
            return TRUE;
        }
    }
    return FALSE;
}

int main(int argc, char **argv)
{
    if (argc > 1 && argv[1][0])
        g_out = argv[1];
    gtk_init(&argc, &argv);
    WebKitWebView *view = WEBKIT_WEB_VIEW(webkit_web_view_new());
    g_mgr = webkit_web_context_get_cookie_manager(webkit_web_view_get_context(view));
    webkit_cookie_manager_set_persistent_storage(
        g_mgr, "/tmp/r4l/login-cookies.sqlite", WEBKIT_COOKIE_PERSISTENT_STORAGE_SQLITE);
    webkit_cookie_manager_set_accept_policy(g_mgr, WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY);
    g_signal_connect(view, "decide-policy", G_CALLBACK(on_decide_policy), NULL);
    webkit_web_view_load_uri(view, "https://www.roblox.com/login");

    g_win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(g_win), "Roblox4Linux - Connexion Roblox");
    gtk_window_set_default_size(GTK_WINDOW(g_win), 960, 720);
    g_signal_connect(g_win, "destroy", G_CALLBACK(gtk_main_quit), NULL);
    gtk_container_add(GTK_CONTAINER(g_win), GTK_WIDGET(view));
    gtk_widget_show_all(g_win);
    g_timeout_add_seconds(1, poll_cookies, NULL);
    gtk_main();
    return g_saved ? 0 : 1;
}
