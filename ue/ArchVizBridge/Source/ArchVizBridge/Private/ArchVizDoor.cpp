// SPDX-License-Identifier: MIT

#include "ArchVizDoor.h"

#include "ArchVizLoadCommon.h"
#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/BoxComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/CollisionProfile.h"
#include "Engine/OverlapResult.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"

namespace ArchViz
{
	namespace
	{
		/** A list of `Num` numbers. */
		bool Numbers(const FJsonObject& Object, const TCHAR* Field, int32 Num, double (&Out)[3])
		{
			const TArray<TSharedPtr<FJsonValue>>* Values = nullptr;
			if (!Object.TryGetArrayField(Field, Values) || Values->Num() != Num)
			{
				return false;
			}
			for (int32 I = 0; I < Num; ++I)
			{
				if (!(*Values)[I]->TryGetNumber(Out[I]))
				{
					return false;
				}
			}
			return true;
		}

		bool ParseMotion(const FJsonObject& Object, FDoor& Out)
		{
			FString Kind;
			if (!Object.TryGetStringField(TEXT("kind"), Kind))
			{
				return false;
			}
			double At[3] = {};
			if (Kind == TEXT("swing"))
			{
				double Degrees = 0;
				if (!Numbers(Object, TEXT("pivot"), 2, At) || !Object.TryGetNumberField(TEXT("degrees"), Degrees))
				{
					return false;
				}
				Out.Motion = EDoorMotion::Swing;
				Out.Pivot = WorldNmToUe(At[0], At[1], 0);
				// Counterclockwise from above in the package; UE's yaw turns the other way.
				Out.Yaw = -Degrees;
				return true;
			}
			if (Kind == TEXT("slide"))
			{
				double By = 0;
				Out.Motion = EDoorMotion::Slide;
				if (!Object.TryGetNumberField(TEXT("by"), By))
				{
					return false;
				}
				Out.By = WorldNmToUe(By, 0, 0);
				return true;
			}
			FString Toward;
			double Top = 0, Radius = 0;
			if (Kind != TEXT("overhead") || !Object.TryGetStringField(TEXT("toward"), Toward) ||
				(Toward != TEXT("left") && Toward != TEXT("right")) || !Object.TryGetNumberField(TEXT("top"), Top) ||
				!Object.TryGetNumberField(TEXT("radius"), Radius) || !(Radius > 0) || !(Top > 0))
			{
				return false;
			}
			Out.Motion = EDoorMotion::Overhead;
			// The left face is the package's +y, which is UE's -y.
			Out.Toward = Toward == TEXT("left") ? -1 : 1;
			Out.Top = WorldNmToUe(0, 0, Top).Z;
			Out.Radius = WorldNmToUe(0, 0, Radius).Z;
			return true;
		}

		/**
		 * The point `Along` an overhead door's track from the sill: how far
		 * back (x) and how high (y). Upright to the head, then a quarter circle,
		 * then level.
		 */
		FVector2D OnTrack(const FDoor& Door, double Along)
		{
			const double Bend = Door.Top;
			const double Arc = Door.Radius * UE_DOUBLE_HALF_PI;
			if (Along <= Bend)
			{
				return FVector2D(0, Along);
			}
			if (Along < Bend + Arc)
			{
				const double Angle = (Along - Bend) / Door.Radius;
				return FVector2D(Door.Radius * (1 - FMath::Cos(Angle)), Bend + Door.Radius * FMath::Sin(Angle));
			}
			return FVector2D(Door.Radius + (Along - Bend - Arc), Door.Top + Door.Radius);
		}

		/**
		 * Where along the track the head of a panel `Height` high is, its foot
		 * at `Foot`: the panel keeps its height, so this is further along than
		 * that on the bend.
		 */
		double HeadOnTrack(const FDoor& Door, double Foot, double Height)
		{
			const FVector2D At = OnTrack(Door, Foot);
			double Low = Foot + Height;
			double High = Low + Door.Radius * UE_DOUBLE_PI;
			for (int32 I = 0; I < 40; ++I)
			{
				const double Middle = (Low + High) / 2;
				if (FVector2D::Distance(At, OnTrack(Door, Middle)) < Height)
				{
					Low = Middle;
				}
				else
				{
					High = Middle;
				}
			}
			return Low;
		}

		/**
		 * The foot and the lean from upright, toward the back, of a panel that
		 * stands from `Low` to `High` when closed, `Gone` of the way along.
		 */
		void OverheadPanel(const FDoor& Door, double Low, double High, double Gone, FVector2D& Foot, double& Lean)
		{
			const double Height = High - Low;
			Foot = OnTrack(Door, Low + Gone);
			const FVector2D Head = OnTrack(Door, HeadOnTrack(Door, Low + Gone, Height));
			Lean = FMath::Atan2(Head.X - Foot.X, Head.Y - Foot.Y);
			if (High <= Door.Top + 0.01)
			{
				return;
			}
			// The panel closes above where the track starts to bend: there is
			// no headroom. It comes down below the level track first, straight,
			// and then eases onto the track, never higher than the level one.
			const double Level = Door.Top + Door.Radius;
			const double Drop = FMath::Max(High - Level, 0.0);
			if (Gone < Drop)
			{
				Foot = FVector2D(0, Low - Gone);
				Lean = 0;
				return;
			}
			const double On = FMath::Min((Gone - Drop) / Door.Radius, 1.0);
			Lean *= On;
			Foot = FMath::Lerp(FVector2D(0, Low - Drop), Foot, On);
			Foot.Y = FMath::Min(Foot.Y, Level - Height * FMath::Cos(Lean));
		}

		/** Whether a leaf's box, posed like that, would be inside a player. */
		bool MeetsPawn(const UWorld& World, const FBox& Closed, const FTransform& Leaf)
		{
			// Touching is not inside.
			const FVector Extent = (Closed.GetExtent() - FVector(0.5)).ComponentMax(FVector(0.1));
			TArray<FOverlapResult> Met;
			return World.OverlapMultiByObjectType(Met, Leaf.TransformPosition(Closed.GetCenter()), Leaf.GetRotation(),
				FCollisionObjectQueryParams(ECC_Pawn), FCollisionShape::MakeBox(Extent));
		}

		void Pose(FPlacedDoor& Door)
		{
			for (int32 I = 0; I < Door.Meshes.Num(); ++I)
			{
				Door.Meshes[I]->SetWorldTransform(
					LeafPose(Door.Door, Door.Door.Leaves[I].Closed, Door.At) * Door.Frame);
			}
		}
	}

	bool ParseDoor(const FJsonObject& Object, FDoor& Out)
	{
		const TSharedPtr<FJsonObject>* Motion = nullptr;
		const TArray<TSharedPtr<FJsonValue>>* Leaves = nullptr;
		if (!Object.TryGetObjectField(TEXT("motion"), Motion) || !ParseMotion(**Motion, Out) ||
			!Object.TryGetArrayField(TEXT("leaves"), Leaves) || Leaves->IsEmpty())
		{
			return false;
		}
		for (const TSharedPtr<FJsonValue>& Value : *Leaves)
		{
			const TSharedPtr<FJsonObject>* Leaf = nullptr;
			double Min[3] = {}, Max[3] = {};
			FDoorLeafFile File;
			if (!Value->TryGetObject(Leaf) || !(*Leaf)->TryGetStringField(TEXT("mesh"), File.Mesh) ||
				!Numbers(**Leaf, TEXT("min"), 3, Min) || !Numbers(**Leaf, TEXT("max"), 3, Max))
			{
				return false;
			}
			File.Closed += WorldNmToUe(Min[0], Min[1], Min[2]);
			File.Closed += WorldNmToUe(Max[0], Max[1], Max[2]);
			Out.Leaves.Add(MoveTemp(File));
		}
		return true;
	}

	FTransform LeafPose(const FDoor& Door, const FBox& Closed, double Open)
	{
		switch (Door.Motion)
		{
		case EDoorMotion::Swing:
		{
			const FQuat Turn = FRotator(0, Door.Yaw * Open, 0).Quaternion();
			return FTransform(Turn, Door.Pivot - Turn.RotateVector(Door.Pivot));
		}
		case EDoorMotion::Slide:
			return FTransform(Door.By * Open);
		default:
		{
			// The panel's foot and head both ride the track, far enough at
			// the end that the foot is past the bend.
			const double Travel = Door.Top + Door.Radius * UE_DOUBLE_HALF_PI;
			FVector2D Foot;
			double Lean = 0;
			OverheadPanel(Door, Closed.Min.Z, Closed.Max.Z, Travel * Open, Foot, Lean);
			const FVector Up(0, Door.Toward * FMath::Sin(Lean), FMath::Cos(Lean));
			const FQuat Turn = FQuat::FindBetweenNormals(FVector::UpVector, Up);
			const double Middle = Closed.GetCenter().Y;
			const FVector From(0, Middle, Closed.Min.Z);
			const FVector To(0, Middle + Door.Toward * Foot.X, Foot.Y);
			return FTransform(Turn, To - Turn.RotateVector(From));
		}
		}
	}

	void PlaceDoor(AActor& Actor, const FElement& Element, FLoadResult& Out)
	{
		FPlacedDoor& Door = Out.Doors.Add(Element.Id);
		Door.Door = Element.Door.GetValue();
		Door.Frame = FTransform(FRotator(0, -90.0 * Element.Rotation, 0), Element.Translation);
		for (const FDoorLeafFile& Leaf : Door.Door.Leaves)
		{
			UStaticMeshComponent* Mesh = NewObject<UStaticMeshComponent>(&Actor);
			Attach(Actor, *Mesh, Element.Translation);
			Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			const FModelSet::FEntry& Entry = *Out.Models->Find(Leaf.Mesh);
			FModelSet::Show(*Mesh, Entry);
			for (int32 S = 0; S < Entry.Model.Sections.Num(); ++S)
			{
				if (const FString* Id =
						Element.MaterialSlots.Find(Entry.Model.Materials[Entry.Model.Sections[S].Material].Name))
				{
					Out.Materials->ApplyToModel(*Mesh, S, *Id);
				}
			}
			UBoxComponent* Box = NewObject<UBoxComponent>(&Actor);
			Box->SetMobility(EComponentMobility::Movable);
			Box->SetupAttachment(Mesh);
			Box->SetRelativeLocation(Leaf.Closed.GetCenter());
			Box->SetBoxExtent(Leaf.Closed.GetExtent(), false);
			Box->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
			Box->RegisterComponent();
			Actor.AddInstanceComponent(Box);
			Door.Meshes.Add(Mesh);
			Door.Boxes.Add(Box);
		}
		Pose(Door);
	}

	void MoveDoor(UWorld& World, FPlacedDoor& Door, float Seconds)
	{
		const double Goal = Door.bOpen ? 1 : 0;
		// In short steps, so a long frame does not carry a leaf past a player.
		constexpr double Longest = 0.05;
		double Left = Seconds / DoorSeconds;
		while (Left > 0 && Door.At != Goal)
		{
			const double Step = FMath::Min(Left, Longest);
			Left -= Step;
			const double Next = Door.bOpen ? FMath::Min(Door.At + Step, 1.0) : FMath::Max(Door.At - Step, 0.0);
			for (const FDoorLeafFile& Leaf : Door.Door.Leaves)
			{
				if (MeetsPawn(World, Leaf.Closed, LeafPose(Door.Door, Leaf.Closed, Next) * Door.Frame))
				{
					return;
				}
			}
			Door.At = Next;
			Pose(Door);
		}
	}
}
