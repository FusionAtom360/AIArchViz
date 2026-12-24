// SPDX-License-Identifier: MIT
// What one look-at costs, which the reticle does ten times a second (T-600):
// the element the ray meets and its slots, from every bookmark in 360
// directions.
//
// It needs a package as `-ArchVizPackage=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_look_at_cost` gives. Otherwise it
// does nothing. It reports and judges nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLookAtCostTest, "ArchViz.LookAtCost",
	ArchViz::Tests::Interaction::InteractionFlags)

bool FArchVizLookAtCostTest::RunTest(const FString&)
{
	FString Package;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package))
	{
		AddInfo(TEXT("skipped: no package (see ue_look_at_cost)"));
		return true;
	}
	ArchViz::Tests::Interaction::FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Package, Error)))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	TArray<FVector> Eyes;
	for (const ArchViz::FBookmark& Mark : Loaded.Scene.Bookmarks)
	{
		Eyes.Add(Mark.Eye);
	}
	if (Eyes.IsEmpty())
	{
		// The middle of what is there, and one corner of it, at eye height.
		FBox Box(ForceInit);
		for (const TPair<FString, USceneComponent*>& Pair : Loaded.Elements)
		{
			Box += Pair.Value->Bounds.GetBox();
		}
		Eyes.Add(FVector(Box.GetCenter().X, Box.GetCenter().Y, 162));
		Eyes.Add(FVector(Box.Min.X - 100, Box.Min.Y - 100, 162));
	}
	TArray<double> Milliseconds;
	int32 Met = 0;
	for (const FVector& Eye : Eyes)
	{
		for (int32 Pitch = -45; Pitch <= 45; Pitch += 10)
		{
			for (int32 Yaw = 0; Yaw < 360; Yaw += 10)
			{
				const FVector End = Eye + FRotator(Pitch, Yaw, 0).Vector() * 1e6;
				const double Start = FPlatformTime::Seconds();
				FString Face;
				const FString Element = Viewer->ElementAt(Eye, End, &Face);
				const TArray<FString> Slots = Viewer->SlotsOf(Element, &Face);
				Milliseconds.Add((FPlatformTime::Seconds() - Start) * 1000);
				Met += Element.IsEmpty() ? 0 : 1;
			}
		}
	}
	Milliseconds.Sort();
	double Sum = 0;
	for (const double Time : Milliseconds)
	{
		Sum += Time;
	}
	const FString Line = FString::Printf(
		TEXT("LookAtCost %s: %d elements, %d rays (%d met), mean %.3f ms, median %.3f, p95 %.3f, max %.3f"),
		*FPaths::GetCleanFilename(Package), Loaded.Elements.Num(), Milliseconds.Num(), Met, Sum / Milliseconds.Num(),
		Milliseconds[Milliseconds.Num() / 2], Milliseconds[Milliseconds.Num() * 95 / 100], Milliseconds.Last());
	AddInfo(Line);
	UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
	return true;
}

#endif
