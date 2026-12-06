using Andruna.Manager.Core.Layout;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Andruna.Manager.Pages;

/// <summary>
/// A page header: the first child is the title, the others are commands.
/// One line when it fits; otherwise the title keeps its line and the
/// commands wrap below it (<see cref="HeaderLayout"/>). The flow direction
/// mirrors it in Hebrew.
/// </summary>
public sealed partial class HeaderPanel : Panel
{
    public double Spacing { get; set; } = 8;

    public double RowSpacing { get; set; } = 12;

    private (HeaderSlot[] Slots, double Height, bool OneLine) Layout(double width)
    {
        var visible = Children.Where(c => c.Visibility == Visibility.Visible).ToList();
        if (visible.Count == 0)
        {
            return ([], 0, true);
        }

        var commands = visible.Skip(1).Select(c => ((double)c.DesiredSize.Width, (double)c.DesiredSize.Height)).ToList();
        return HeaderLayout.Arrange((visible[0].DesiredSize.Width, visible[0].DesiredSize.Height), commands, width, Spacing, RowSpacing);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        var infinite = new Size(double.PositiveInfinity, double.PositiveInfinity);
        foreach (var child in Children)
        {
            child.Measure(infinite);
        }

        var width = double.IsInfinity(availableSize.Width)
            ? Children.Where(c => c.Visibility == Visibility.Visible).Sum(c => c.DesiredSize.Width + Spacing)
            : availableSize.Width;
        var (slots, height, _) = Layout(width);

        // A child narrower than its natural width (only in a very narrow
        // window) is measured again at that width, so it wraps or trims.
        var visible = Children.Where(c => c.Visibility == Visibility.Visible).ToList();
        for (var i = 0; i < slots.Length; i++)
        {
            if (slots[i].Width < visible[i].DesiredSize.Width)
            {
                visible[i].Measure(new Size(slots[i].Width, double.PositiveInfinity));
            }
        }

        return new Size(width, height);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var (slots, height, _) = Layout(finalSize.Width);
        var visible = Children.Where(c => c.Visibility == Visibility.Visible).ToList();
        for (var i = 0; i < slots.Length; i++)
        {
            var s = slots[i];
            visible[i].Arrange(new Rect(s.X, s.Y, s.Width, Math.Max(s.Height, visible[i].DesiredSize.Height)));
        }

        return new Size(finalSize.Width, Math.Max(height, finalSize.Height));
    }
}
