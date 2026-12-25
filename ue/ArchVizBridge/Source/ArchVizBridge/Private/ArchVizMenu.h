// SPDX-License-Identifier: MIT
// The Esc menu (T-601, mockups 23 and 27): the scene blurred and dimmed, and a
// panel at the right with its tabs and, docked, Resume and Quit. Sizes are the
// mockups' pixels, scaled with the window from 720 lines up.

#pragma once

#include "ArchVizOverlay.h"
#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"

class AArchVizPawn;
class SBox;
class SScrollBox;

class SArchVizMenu : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SArchVizMenu) {}
		SLATE_ARGUMENT(AArchVizPawn*, Pawn)
	SLATE_END_ARGS()

	void Construct(const FArguments& Args);

	/** A slider on Light or Display is held: the blur and dimming go (mockup 25). */
	void SetAdjusting(bool bHeld);

	/** Makes the title, tabs and tab's content again from what the pawn holds. */
	void Refresh();

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override;

private:
	TSharedRef<SWidget> Header();
	TSharedRef<SWidget> Tabs();
	TSharedRef<SWidget> Docked();
	TSharedRef<SWidget> ProjectTab();
	TSharedRef<SWidget> Loaded();
	/** A reload's step, count and thin line (T-670). */
	TSharedRef<SWidget> ReloadProgress();
	TSharedRef<SWidget> GoTo();
	TSharedRef<SWidget> Proposed();
	TSharedRef<SWidget> ProposedRows();
	TSharedRef<SWidget> ControlsTab();
	TSharedRef<SWidget> LightTab();
	TSharedRef<SWidget> SunSection();
	/** The Date and time side of the Sun section (T-603, mockups 22 and 24). */
	TSharedRef<SWidget> ByDate();
	/** The Direction side: bearing and elevation (T-602). */
	TSharedRef<SWidget> ByDirection();
	TSharedRef<SWidget> Lamps();
	TSharedRef<SWidget> DisplayTab();
	TSharedRef<SWidget> Picture();
	TSharedRef<SWidget> WindowSection();

	/** How large a pixel of the mockups is drawn. */
	float Scale() const;

	/** Closes the menu and goes to the viewpoint; nothing without one. */
	void Go(int32 Number);

	TWeakObjectPtr<AArchVizPawn> Pawn;
	TSharedPtr<SBox> Panel;
	/** The subjects of the Proposed list whose lines show. */
	TSet<FString> Open;
	/** The list on screen, and how far it was scrolled: kept over a rebuild. */
	TSharedPtr<SScrollBox> List;
	float Scrolled = 0;
	/** The same for the Light tab's lamps. */
	TSharedPtr<SScrollBox> LampList;
	float LampScrolled = 0;
	/** The blur and the dimming behind the panel. */
	TSharedPtr<SWidget> Blur;
	TSharedPtr<SWidget> Dim;
};
