using S6.Probe;

return args switch
{
    ["binder-serve"] => BinderBench.Serve(),
    ["binder-call", var n] => BinderBench.Call(int.Parse(n)),
    ["pipe-ping", var pipe, var n] => await PipeBench.Ping(pipe, int.Parse(n)),
    ["dialog", var instance, var n, var mode, var manager] => await DialogBench.Run(instance, int.Parse(n), mode, manager),
    _ => Usage(),
};

static int Usage()
{
    Console.Error.WriteLine("usage: S6.Probe binder-serve | binder-call <iters> | pipe-ping <instance> <iters> | dialog <instance> <n> warm|cold <Andruna.Manager.exe>");
    return 2;
}
