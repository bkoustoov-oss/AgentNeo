%% AgentNeo Erlang/OTP Supervisor Blueprint
%% Manages isolated adapter port workers, circuit breakers, and bounded drill-down.
-module(agentneo_sup).
-behaviour(supervisor).

-export([start_link/0, init/1]).

start_link() ->
    supervisor:start_link({local, ?MODULE}, ?MODULE, []).

init([]) ->
    SupFlags = #{
        strategy => one_for_one,
        intensity => 5,
        period => 10
    },
    CoreWorker = #{
        id => agentneo_core_port,
        start => {agentneo_port, start_link, ["agentneo", ["serve"]]},
        restart => permanent,
        shutdown => 5000,
        type => worker,
        modules => [agentneo_port]
    },
    {ok, {SupFlags, [CoreWorker]}}.
