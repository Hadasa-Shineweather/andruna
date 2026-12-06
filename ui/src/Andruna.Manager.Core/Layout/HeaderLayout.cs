namespace Andruna.Manager.Core.Layout;

/// <summary>A child's place in a header, in the panel's own coordinates (start edge at 0).</summary>
public readonly record struct HeaderSlot(double X, double Y, double Width, double Height);

/// <summary>
/// The layout of a page header: a title followed by commands (buttons, a
/// search box). When everything fits on one line, the title is at the start
/// and the commands at the end. When it does not, the title keeps its own
/// line at its natural width (it never breaks inside a word, whatever the
/// language), and the commands go below it, wrapping onto further lines
/// from the start edge. Right to left is the same layout mirrored by the
/// panel's flow direction.
/// </summary>
public static class HeaderLayout
{
    /// <summary>
    /// Places <paramref name="title"/> and <paramref name="commands"/> (natural
    /// sizes) in <paramref name="width"/>. Returns the slots, title first, and
    /// the height used.
    /// </summary>
    public static (HeaderSlot[] Slots, double Height, bool OneLine) Arrange(
        (double Width, double Height) title,
        IReadOnlyList<(double Width, double Height)> commands,
        double width,
        double spacing,
        double rowSpacing)
    {
        var slots = new HeaderSlot[commands.Count + 1];
        var commandsWidth = commands.Sum(c => c.Width) + (spacing * Math.Max(0, commands.Count - 1));
        var oneLine = commands.Count == 0 || title.Width + spacing + commandsWidth <= width;
        if (oneLine)
        {
            var height = Math.Max(title.Height, commands.Count == 0 ? 0 : commands.Max(c => c.Height));
            var titleWidth = Math.Max(title.Width, width - commandsWidth - (commands.Count == 0 ? 0 : spacing));
            slots[0] = new HeaderSlot(0, (height - title.Height) / 2, titleWidth, title.Height);
            var x = width - commandsWidth;
            for (var i = 0; i < commands.Count; i++)
            {
                var c = commands[i];
                slots[i + 1] = new HeaderSlot(x, (height - c.Height) / 2, c.Width, c.Height);
                x += c.Width + spacing;
            }

            return (slots, height, true);
        }

        // The title alone on its line; only narrower than its natural width
        // when the whole header is (it then wraps between words).
        slots[0] = new HeaderSlot(0, 0, Math.Min(title.Width, width), title.Height);
        var y = title.Height + rowSpacing;
        var rowStart = 0;
        var rowX = 0.0;
        var rowHeight = 0.0;

        void CloseRow(int end)
        {
            for (var k = rowStart; k < end; k++)
            {
                var s = slots[k + 1];
                slots[k + 1] = s with { Y = y + ((rowHeight - s.Height) / 2) };
            }
        }

        for (var i = 0; i < commands.Count; i++)
        {
            var c = commands[i];
            var w = Math.Min(c.Width, width);
            if (i > rowStart && rowX + w > width)
            {
                CloseRow(i);
                y += rowHeight + rowSpacing;
                rowStart = i;
                rowX = 0;
                rowHeight = 0;
            }

            slots[i + 1] = new HeaderSlot(rowX, 0, w, c.Height);
            rowX += w + spacing;
            rowHeight = Math.Max(rowHeight, c.Height);
        }

        CloseRow(commands.Count);
        return (slots, y + rowHeight, false);
    }
}
