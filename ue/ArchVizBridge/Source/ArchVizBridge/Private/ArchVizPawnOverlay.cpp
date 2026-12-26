// SPDX-License-Identifier: MIT
// What the pawn has to say on the walking view (T-600): the reticle, the prompt
// and the line.

#include "ArchVizPawn.h"

#include "ArchVizViewer.h"

namespace
{
	/** How long the line of a key stays. */
	constexpr float LineStays = 3;
}

TArray<FString> AArchVizPawn::LookedAt(FString& Element, FString& Face) const
{
	const FVector Eye = EyeLocation();
	Element = Viewer->ElementAt(Eye, Eye + GetViewRotation().Vector() * 1e6, &Face);
	TArray<FString> Slots = Viewer->SlotsOf(Element, &Face);
	// A slot with one option has nothing for E to change.
	Slots.RemoveAll([this](const FString& Slot) { return Viewer->Prompt(Slot).Label.IsEmpty(); });
	return Slots;
}

void AArchVizPawn::UpdatePrompt()
{
	Prompt = ArchViz::FPrompt();
	if (bMenuOpen)
	{
		return;
	}
	// Looking through every mesh is for scenes that have something to offer.
	if (!Viewer || (Viewer->Loaded().Scene.VariantSlots.IsEmpty() && Viewer->Loaded().Doors.IsEmpty() &&
			!Viewer->HasLightSwitches()))
	{
		return;
	}
	FString Element, Face;
	const TArray<FString> Slots = LookedAt(Element, Face);
	if (Slots.IsEmpty())
	{
		return;
	}
	// The slot E would cycle: the one Q picked, on the element and face it was
	// picked on.
	const bool bPicked = Element == Focused && Face == FocusedFace;
	const int32 At = bPicked ? Picked % Slots.Num() : 0;
	Prompt = Viewer->Prompt(Slots[At]);
	if (Slots.Num() > 1)
	{
		Prompt.Which = FString::Printf(TEXT("%d of %d"), At + 1, Slots.Num());
	}
}

ArchViz::EReticle AArchVizPawn::Reticle() const
{
	if (bSunTurning || bMenuOpen)
	{
		return ArchViz::EReticle::Hidden;
	}
	return Prompt.Label.IsEmpty() ? ArchViz::EReticle::Open : ArchViz::EReticle::Solid;
}

void AArchVizPawn::Say(const FString& Text, bool bError)
{
	Status = Text;
	bStatusError = bError;
	StatusFor = LineStays;
	// A key pressed after T takes the place the sun's line lingers in.
	if (!bSunKey)
	{
		SunLineFor = 0;
		SunLine.Empty();
	}
}

void AArchVizPawn::UpdateLine(float DeltaSeconds)
{
	if (Status.IsEmpty() || bStatusError)
	{
		return;
	}
	StatusFor -= DeltaSeconds;
	if (StatusFor <= 0)
	{
		Status.Empty();
	}
}

ArchViz::FLine AArchVizPawn::Line() const
{
	if (!SunLine.IsEmpty())
	{
		return { SunLine, false };
	}
	return { Status, bStatusError };
}
