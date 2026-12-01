#if NET
using System;
using System.Collections;
using System.Collections.Generic;
using System.Management.Automation;
using System.Management.Automation.Subsystem.Feedback;
using System.Threading;

namespace Pwrs
{
    /// <summary>
    /// Base of every generated feedback provider. The generated subclass
    /// names the module, the provider's id in it, and what PowerShell
    /// shows of it; this class passes the engine's context to the native
    /// provider and shapes its answer into a FeedbackItem. PowerShell asks
    /// every provider at once, each on a thread of its pool, and drops one
    /// that throws, as it drops a compiled provider's exception.
    /// </summary>
    public abstract class FeedbackBase : IFeedbackProvider
    {
        protected abstract NativeModule Module { get; }
        protected abstract uint FeedbackId { get; }

        public abstract Guid Id { get; }
        public abstract string Name { get; }
        public abstract string Description { get; }
        public abstract FeedbackTrigger Trigger { get; }

        public FeedbackItem? GetFeedback(FeedbackContext context, CancellationToken token)
        {
            object?[]? cells = Module.Feedback(FeedbackId, context);
            if (cells == null) return null;
            if (cells.Length < 4) throw new PwrsException($"the feedback provider {Name} returned {cells.Length} cells, not the header, actions, footer and layout");
            var actions = new List<string>();
            if (Bare(cells[1]) is IEnumerable items && !(Bare(cells[1]) is string))
            {
                foreach (object? action in items) actions.Add(Bare(action)?.ToString() ?? string.Empty);
            }
            string header = Bare(cells[0])?.ToString() ?? string.Empty;
            string? footer = Bare(cells[2])?.ToString();
            FeedbackDisplayLayout layout = Bare(cells[3]) is int l && l == 1 ? FeedbackDisplayLayout.Landscape : FeedbackDisplayLayout.Portrait;
            return new FeedbackItem(header, actions, footer!, layout);
        }

        private static object? Bare(object? value) => value is PSObject wrapped ? wrapped.BaseObject : value;
    }
}
#endif
