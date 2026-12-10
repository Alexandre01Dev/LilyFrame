// Une ligne JSON par ordre, une ligne JSON par réponse :
//   {"op":"open","entry":"…/src/boutique.fletx"}      → {"ok":true} ou {"ok":false,"message":…}
//   {"op":"prepare","request":"{id,expr,scope?}"}     → {"answer":"…"} (erreur de compilation) ou {"payload":"{id,js}"}
//   {"op":"complete","payload":"…"}                   → {"answer":"{id,ok,value,type,ms}|{id,ok:false,error}"}
using System.Text.Json;
using System.Text.Json.Nodes;
using Froglet.Js.Web;
// Avec HOT_RELOAD :
//   {"op":"reload","entry":"…"}  → {"payload":"{type:reload,js,templates}"} ou {"diagnostics":[{code,message,file,line,column}]}
// et une notice de la page ({type:reloaded|reloadFailed}) passe par complete, rendue telle quelle.

FletWebEvalSession? session = null;
Console.InputEncoding = System.Text.Encoding.UTF8;
Console.OutputEncoding = new System.Text.UTF8Encoding(false);
string? ligne;
while ((ligne = Console.ReadLine()) != null)
{
    JsonObject reponse = new();
    try
    {
        JsonObject ordre = JsonNode.Parse(ligne)!.AsObject();
        string op = (string?)ordre["op"] ?? "";
        if (op == "open")
        {
            string entree = (string)ordre["entry"]!;
            session = FletWebEvalSession.Open(entree,
                () => FletWebCompiler.CreateHost([new Froglet.Moss.MossSourceModuleProvider()]));
            reponse["ok"] = true;
        }
        else if (session is null)
        {
            reponse["ok"] = false;
            reponse["message"] = "no session: open first";
        }
        else if (op == "prepare")
        {
            FletWebEvalStep pas = session.Prepare((string)ordre["request"]!);
            if (pas.Answer is not null) { reponse["answer"] = pas.Answer; }
            if (pas.PagePayload is not null) { reponse["payload"] = pas.PagePayload; }
        }
#if HOT_RELOAD
        else if (op == "reload")
        {
            FletWebReloadStep pas = session.PrepareReload((string)ordre["entry"]!);
            if (pas.PagePayload is not null)
            {
                reponse["payload"] = pas.PagePayload;
            }
            else
            {
                JsonArray diags = new();
                foreach (Froglet.Diagnostics.Diagnostic g in pas.Diagnostics)
                {
                    diags.Add(new JsonObject
                    {
                        ["code"] = g.Code, ["message"] = g.Message, ["file"] = g.FilePath,
                        ["line"] = g.Position.Line, ["column"] = g.Position.Column,
                    });
                }
                reponse["diagnostics"] = diags;
            }
        }
#endif
        else if (op == "complete")
        {
            reponse["answer"] = session.Complete((string)ordre["payload"]!);
        }
        else
        {
            reponse["ok"] = false;
            reponse["message"] = "unknown op " + op;
        }
    }
    catch (Exception e)
    {
        reponse["ok"] = false;
        reponse["message"] = e.Message;
    }
    Console.WriteLine(reponse.ToJsonString());
    Console.Out.Flush();
}
