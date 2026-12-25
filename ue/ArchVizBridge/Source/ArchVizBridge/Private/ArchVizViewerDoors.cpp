// SPDX-License-Identifier: MIT
// The doors' motion, a frame at a time (T-626).

#include "ArchVizViewer.h"

AArchVizViewer::AArchVizViewer()
{
	PrimaryActorTick.bCanEverTick = true;
}

void AArchVizViewer::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	MoveDoors(DeltaSeconds);
}

void AArchVizViewer::MoveDoors(float Seconds)
{
	for (TPair<FString, ArchViz::FPlacedDoor>& Door : Result.Doors)
	{
		ArchViz::MoveDoor(*GetWorld(), Door.Value, Seconds);
	}
}
