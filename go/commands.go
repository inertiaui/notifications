package notifications

import (
	"context"

	"go.laravel.com/console"
	"go.laravel.com/date"
	"go.laravel.com/schedule"
)

// scheduleCommands runs the commands: unsnooze and send-digests every minute, and prune once a
// day.
func scheduleCommands(_ context.Context, s *schedule.Schedule) {
	s.Command("inertia-notifications:unsnooze").EveryMinute().WithoutOverlapping()
	s.Command("inertia-notifications:send-digests").EveryMinute().WithoutOverlapping()
	s.Command("inertia-notifications:prune").Daily()
}

// unsnoozeCommand brings back the snoozed notifications whose time has come, as new notifications
// at the top of the list.
type unsnoozeCommand struct{}

func (*unsnoozeCommand) Name() string { return "inertia-notifications:unsnooze" }

func (*unsnoozeCommand) Description() string {
	return "Bring back the snoozed notifications whose time has come"
}

func (*unsnoozeCommand) Run(ctx context.Context, out *console.Console) error {
	c := centerOf(ctx)
	rows, err := unsnoozeDue(ctx, date.Now(ctx).Unix())
	if err != nil {
		return err
	}
	if err := c.broadcastCommitted(ctx, rows, recipient{}, "unsnooze"); err != nil {
		return err
	}
	out.Infof("Brought back %d snoozed notifications.", len(rows))

	return nil
}

// pruneCommand deletes the expired announcements, and the notifications older than PruneAfter.
type pruneCommand struct{}

func (*pruneCommand) Name() string { return "inertia-notifications:prune" }

func (*pruneCommand) Description() string {
	return "Delete expired announcements and the notifications older than the retention period"
}

func (*pruneCommand) Run(ctx context.Context, out *console.Console) error {
	c := centerOf(ctx)
	at := date.Now(ctx)
	var olderThan int64
	if c.config.PruneAfter > 0 {
		olderThan = at.Add(-c.config.PruneAfter).Unix()
	}
	deleted, err := prune(ctx, at.Unix(), olderThan)
	if err != nil {
		return err
	}
	out.Infof("Deleted %d notifications.", deleted)

	return nil
}
